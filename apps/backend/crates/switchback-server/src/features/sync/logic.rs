//! Pure date-range, cron-cadence, cursor, triage-input, and proposal construction logic (ZERO I/O).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Duration, LocalResult, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use switchback_ai::{PlannedSessionSummary, SyncTriageInput, SyncTriageResult};
use switchback_domain::{
    DecisionLayer, PlannedWorkout, Proposal, ProposalDiff, ProposalDiffOp, ProposalStatus,
    ProposalTrigger, ReadinessBand, RecommendedAction, RecoverySensitivity, SyncJobId, SyncTrigger,
    User, validate_date_str,
};
use switchback_engine::{ReadinessEvaluation, scale_recovery_budget};
use uuid::Uuid;

use crate::features::sync::error::SyncError;
use crate::features::sync::models::TriggerSyncRequest;
use crate::features::sync::repo::SyncJobCursor;

/// Lease duration in seconds for `sync_locks/current` (3× Cloud Run 60s timeout margin).
pub const LEASE_TTL_SECS: i64 = 180;
/// Maximum manual sync window span in days.
pub const MAX_SYNC_SPAN_DAYS: i64 = 90;
/// Default manual sync backfill window in days.
pub const DEFAULT_SYNC_BACKFILL_DAYS: u32 = 7;
/// Automatic initial manual sync backfill window in days when baseline wellness history is incomplete.
pub const INITIAL_SYNC_BACKFILL_DAYS: u32 = 42;
/// Minimum wellness days required in the trailing 42-day window for a complete ACWR baseline.
pub const MIN_BASELINE_WELLNESS_DAYS: usize = 28;

/// Parsed Cloud Scheduler cron slot discriminator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CronSlot {
    /// Morning sync window (`morning_sync_time`).
    Morning,
    /// Evening sync window (`evening_sync_time`).
    Evening,
    /// Hourly auto-dispatch honoring each user's configured morning or evening hour.
    Auto,
    /// Manual batch execution across enabled users.
    ManualBatch,
}

impl CronSlot {
    /// Returns the canonical wire string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Evening => "evening",
            Self::Auto => "auto",
            Self::ManualBatch => "manual_batch",
        }
    }

    /// Maps a cron slot to its corresponding [`SyncTrigger`].
    #[must_use]
    pub const fn to_trigger(self) -> SyncTrigger {
        match self {
            Self::Morning | Self::Auto | Self::ManualBatch => SyncTrigger::CronMorning,
            Self::Evening => SyncTrigger::CronEvening,
        }
    }
}

/// Parses and validates a cron slot string.
///
/// # Errors
/// Returns [`SyncError::Validation`] for unrecognized slots.
pub fn parse_cron_slot(raw: &str) -> Result<CronSlot, SyncError> {
    match raw.trim() {
        "morning" => Ok(CronSlot::Morning),
        "evening" => Ok(CronSlot::Evening),
        "auto" | "hourly" => Ok(CronSlot::Auto),
        "manual_batch" => Ok(CronSlot::ManualBatch),
        _ => Err(SyncError::Validation {
            field: "slot".to_owned(),
            code: "invalid_slot".to_owned(),
            message: "slot must be one of: morning, evening, auto, hourly, manual_batch".to_owned(),
        }),
    }
}

/// Resolves sync request date range defaults (`7d`) and enforces `1..=90` day spans.
///
/// # Errors
/// Returns [`SyncError::Validation`] on malformed dates, reversed range, or excessive span.
pub fn resolve_sync_date_range(
    req: &TriggerSyncRequest,
    today: NaiveDate,
) -> Result<(NaiveDate, NaiveDate), SyncError> {
    if req.start_date.is_some() || req.end_date.is_some() {
        let end_date = match req.end_date.as_deref() {
            Some(raw) => parse_date(raw, "end_date")?,
            None => today,
        };
        let start_date = if let Some(raw) = req.start_date.as_deref() {
            parse_date(raw, "start_date")?
        } else {
            let days = i64::from(
                req.backfill_days
                    .unwrap_or(DEFAULT_SYNC_BACKFILL_DAYS)
                    .clamp(1, 90),
            );
            end_date - Duration::days(days - 1)
        };
        if start_date > end_date {
            return Err(SyncError::Validation {
                field: "start_date".to_owned(),
                code: "range_order".to_owned(),
                message: "start_date must not be after end_date".to_owned(),
            });
        }
        let span = (end_date - start_date).num_days() + 1;
        if span > MAX_SYNC_SPAN_DAYS {
            return Err(SyncError::Validation {
                field: "end_date".to_owned(),
                code: "range_too_large".to_owned(),
                message: format!("date range cannot exceed {MAX_SYNC_SPAN_DAYS} days"),
            });
        }
        return Ok((start_date, end_date));
    }

    let backfill = req.backfill_days.unwrap_or(DEFAULT_SYNC_BACKFILL_DAYS);
    if !(1..=90).contains(&backfill) {
        return Err(SyncError::Validation {
            field: "backfill_days".to_owned(),
            code: "range".to_owned(),
            message: "backfill_days must be between 1 and 90".to_owned(),
        });
    }
    let start_date = today - Duration::days(i64::from(backfill) - 1);
    Ok((start_date, today))
}

/// Parses the user's configured IANA timezone string, falling back to `UTC`.
#[must_use]
pub fn parse_user_tz(raw: &str) -> Tz {
    raw.trim().parse::<Tz>().unwrap_or(Tz::UTC)
}

/// Computes the local-hour deduplication token (`YYYY-MM-DDTHH`) in `tz`.
#[must_use]
pub fn compute_local_cron_slot(now_utc: DateTime<Utc>, tz: Tz) -> String {
    now_utc.with_timezone(&tz).format("%Y-%m-%dT%H").to_string()
}

/// Returns the matching [`SyncTrigger`] when `user` is due for `slot` at `triggered_at`.
///
/// Honors `auto_sync_enabled`, the user's configured IANA timezone, and hourly `last_cron_slot`
/// deduplication. For [`CronSlot::Auto`], matches either the morning or evening configured hour.
#[must_use]
pub fn matching_trigger_for_cron_slot(
    user: &User,
    slot: CronSlot,
    triggered_at: DateTime<Utc>,
) -> Option<SyncTrigger> {
    if !user.settings.auto_sync_enabled {
        return None;
    }
    let tz = parse_user_tz(&user.profile.timezone);
    let current_slot = compute_local_cron_slot(triggered_at, tz);
    if user.last_cron_slot.as_deref() == Some(current_slot.as_str()) {
        return None;
    }
    let local_hour = triggered_at.with_timezone(&tz).hour();
    match slot {
        CronSlot::ManualBatch => Some(SyncTrigger::CronMorning),
        CronSlot::Morning => (parse_hour(&user.settings.morning_sync_time) == Some(local_hour))
            .then_some(SyncTrigger::CronMorning),
        CronSlot::Evening => (parse_hour(&user.settings.evening_sync_time) == Some(local_hour))
            .then_some(SyncTrigger::CronEvening),
        CronSlot::Auto => {
            if parse_hour(&user.settings.morning_sync_time) == Some(local_hour) {
                Some(SyncTrigger::CronMorning)
            } else if parse_hour(&user.settings.evening_sync_time) == Some(local_hour) {
                Some(SyncTrigger::CronEvening)
            } else {
                None
            }
        }
    }
}

/// Checks whether `user` is due for scheduled sync in `slot` at `triggered_at`.
#[must_use]
pub fn is_user_due_for_cron_slot(user: &User, slot: CronSlot, triggered_at: DateTime<Utc>) -> bool {
    matching_trigger_for_cron_slot(user, slot, triggered_at).is_some()
}

/// Computes the next future morning and evening sync UTC instants in the user's timezone.
#[must_use]
pub fn next_sync_instants(
    now_utc: DateTime<Utc>,
    tz: Tz,
    morning_hhmm: &str,
    evening_hhmm: &str,
) -> (DateTime<Utc>, DateTime<Utc>) {
    (
        next_occurrence_utc(now_utc, tz, morning_hhmm, 4),
        next_occurrence_utc(now_utc, tz, evening_hhmm, 20),
    )
}

/// Encodes a [`SyncJobCursor`] as an opaque base64url token.
#[must_use]
pub fn encode_job_cursor(cursor: &SyncJobCursor) -> String {
    let bytes = serde_json::to_vec(cursor).unwrap_or_default();
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Decodes an opaque base64url sync job cursor token.
///
/// # Errors
/// Returns [`SyncError::BadRequest`] if malformed or oversized.
pub fn decode_job_cursor(raw: &str) -> Result<SyncJobCursor, SyncError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err(SyncError::BadRequest(
            "Invalid pagination cursor.".to_owned(),
        ));
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(trimmed.as_bytes())
        .map_err(|_| SyncError::BadRequest("Invalid pagination cursor.".to_owned()))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| SyncError::BadRequest("Invalid pagination cursor.".to_owned()))
}

/// Constructs a sanitized [`SyncTriageInput`] from engine readiness and today's workouts.
#[must_use]
pub fn build_sync_triage_input(
    date: NaiveDate,
    eval: &ReadinessEvaluation,
    sensitivity: RecoverySensitivity,
    today_workouts: &[PlannedWorkout],
) -> SyncTriageInput {
    // ALLOW: sleep durations and debt in seconds fit accurately in f64 minutes/hours.
    #[allow(clippy::cast_precision_loss)]
    let sleep_duration_min = eval.sleep_duration_sec.map(|s| s as f64 / 60.0);
    // ALLOW: sleep debt seconds fit accurately in f64.
    #[allow(clippy::cast_precision_loss)]
    let sleep_debt_hours_7d = eval.sleep_debt_sec_7d.map(|s| s as f64 / 3600.0);
    let planned_sessions_today = today_workouts
        .iter()
        .map(|w| PlannedSessionSummary::from_domain(w, "Active Plan"))
        .collect();

    SyncTriageInput {
        date: date.to_string(),
        readiness_score: eval.score,
        hrv_ms: eval.hrv_ms,
        hrv_delta_pct: eval.hrv_delta_pct,
        resting_hr_bpm: eval.resting_hr_bpm,
        resting_hr_delta_bpm: eval.rhr_delta_bpm,
        sleep_duration_min,
        sleep_debt_hours_7d,
        ctl: eval.ctl,
        atl: eval.atl,
        tsb: eval.tsb,
        acwr: eval.acwr,
        stress_avg: eval.stress_avg,
        body_battery_morning: eval.body_battery_morning,
        recovery_sensitivity: sensitivity,
        missed_key_sessions_7d: 0,
        planned_sessions_today,
        active_life_events: Vec::new(),
    }
}

/// Builds a deterministic fallback triage result when Layer 2 AI is unavailable.
#[must_use]
pub fn deterministic_triage_fallback(eval: &ReadinessEvaluation) -> SyncTriageResult {
    let recommended_action = if !eval.overtraining.should_escalate {
        RecommendedAction::KeepPlan
    } else if eval.band == ReadinessBand::Rest {
        RecommendedAction::SwapRest
    } else {
        RecommendedAction::DowngradeToday
    };
    SyncTriageResult {
        decision_layer: DecisionLayer::Deterministic,
        model: "switchback-engine".to_owned(),
        overtraining_risk: eval.overtraining.risk_score,
        missed_key_session: 0.0,
        schedule_conflict: 0.0,
        recommended_action,
        action_confidence: 0.75,
        action_probabilities: std::collections::BTreeMap::new(),
        session_readiness_fit: match eval.band {
            ReadinessBand::Ready => 3.5,
            ReadinessBand::Caution => 2.0,
            ReadinessBand::Rest => 0.8,
        },
        session_fit_confidence: 0.75,
        usage: switchback_ai::TokenUsage::zero("deterministic", "switchback-engine"),
    }
}

/// Borrowed inputs for [`build_proposal_from_triage`].
pub struct TriageProposalInput<'a> {
    /// Sync job ID that triggered triage.
    pub job_id: &'a SyncJobId,
    /// Target local calendar date for the proposal.
    pub end_date: NaiveDate,
    /// UTC timestamp when the proposal is generated.
    pub now: DateTime<Utc>,
    /// Readiness evaluation result.
    pub eval: &'a ReadinessEvaluation,
    /// Score penalty from active life events.
    pub event_penalty: f64,
    /// Layer 2/3 triage result.
    pub triage: &'a SyncTriageResult,
    /// Today's scheduled workouts eligible for adjustment.
    pub today_workouts: &'a [PlannedWorkout],
}

/// Builds an adaptive [`Proposal`] from triage output and today's scheduled workouts.
///
/// Returns `None` when `recommended_action == KeepPlan` or when no actionable workout targets
/// exist (avoids fabricating dangling `plan_id` / `workout_id` references).
#[must_use]
pub fn build_proposal_from_triage(input: &TriageProposalInput<'_>) -> Option<Proposal> {
    let TriageProposalInput {
        job_id,
        end_date,
        now,
        eval,
        event_penalty,
        triage,
        today_workouts,
    } = *input;
    if triage.recommended_action == RecommendedAction::KeepPlan || today_workouts.is_empty() {
        return None;
    }

    let base_budget_tss: f64 = today_workouts
        .iter()
        .map(|w| w.planned_tss.max(0.0))
        .sum::<f64>()
        .max(10.0);
    let band = match triage.recommended_action {
        RecommendedAction::SwapRest => ReadinessBand::Rest,
        RecommendedAction::DowngradeToday | RecommendedAction::RestructureWeek => {
            ReadinessBand::Caution
        }
        RecommendedAction::KeepPlan => eval.band,
    };
    let scaled = scale_recovery_budget(base_budget_tss, band, eval.acwr, today_workouts);

    let mut affected_plan_ids = Vec::new();
    let diffs: Vec<ProposalDiff> = scaled
        .workouts
        .iter()
        .filter(|rec| (rec.scale_factor - 1.0).abs() >= 1e-3 || rec.recommend_skip)
        .map(|rec| {
            if !affected_plan_ids.contains(&rec.plan_id) {
                affected_plan_ids.push(rec.plan_id.clone());
            }
            build_triage_proposal_diff(rec, end_date, today_workouts)
        })
        .collect();
    if diffs.is_empty() {
        return None;
    }

    let id = switchback_domain::ProposalId::new(Uuid::new_v4().to_string()).ok()?;
    let title = match triage.recommended_action {
        RecommendedAction::SwapRest => "Swap today's load for active recovery".to_owned(),
        RecommendedAction::RestructureWeek => "Rebalance upcoming training week".to_owned(),
        _ => "Trim today's training intensity".to_owned(),
    };
    let hrv_part = eval
        .hrv_delta_pct
        .map_or_else(|| "unavailable".to_owned(), |d| format!("{d:+.1}% vs 30d"));
    let rhr_part = eval.rhr_delta_bpm.map_or_else(
        || "unavailable".to_owned(),
        |d| format!("{d:+.1} bpm vs 30d"),
    );
    let adjusted_score = (eval.score - event_penalty).clamp(0.0, 100.0);
    let situational_brief = format!(
        "Readiness {:.0}/100 ({}) on {end_date}. HRV: {hrv_part}; RHR: {rhr_part}; overtraining risk {:.0}%.",
        adjusted_score,
        band_label(eval.band),
        triage.overtraining_risk * 100.0
    );

    Some(Proposal {
        id,
        status: ProposalStatus::Pending,
        trigger: ProposalTrigger::Sync,
        decision_layer: triage.decision_layer,
        recommended_action: triage.recommended_action,
        title,
        situational_brief,
        rationale: "Supporting sessions are trimmed first to protect primary plan objectives."
            .to_owned(),
        overtraining_risk: triage.overtraining_risk,
        missed_key_session: triage.missed_key_session,
        schedule_conflict: triage.schedule_conflict,
        confidence: triage.action_confidence,
        affected_plan_ids,
        diffs,
        sync_job_id: Some(job_id.clone()),
        life_event_id: None,
        conversation_id: None,
        idempotency_token: format!("sync-{}-{end_date}", job_id.as_str()),
        decision_note: None,
        decided_at: None,
        expires_at: now + Duration::hours(48),
        version: 1,
        created_at: now,
        updated_at: now,
    })
}

fn build_triage_proposal_diff(
    rec: &switchback_engine::ScaledWorkoutRecommendation,
    end_date: NaiveDate,
    today_workouts: &[PlannedWorkout],
) -> ProposalDiff {
    let op = if rec.recommend_skip {
        ProposalDiffOp::SkipSession
    } else {
        ProposalDiffOp::ModifySession
    };
    let source_workout = today_workouts.iter().find(|w| w.id == rec.workout_id);
    let original_date = source_workout.map_or(end_date, |w| w.date).to_string();
    let original_title = source_workout.map_or("Planned Session", |w| w.title.as_str());
    let original_intensity =
        source_workout.map_or("moderate", |w| workout_intensity_wire(w.intensity));
    let original_duration_min = (rec.original_duration_sec.max(0) + 30) / 60;
    let recommended_duration_min = (rec.recommended_duration_sec.max(0) + 30) / 60;
    let after_title = if rec.recommend_skip {
        format!("Rest / Skip: {original_title}")
    } else {
        format!("Easy Scaled: {original_title}")
    };
    let after_intensity = if rec.recommend_skip {
        "recovery"
    } else {
        "easy"
    };
    let before = serde_json::json!({
        "date": original_date,
        "title": original_title,
        "intensity": original_intensity,
        "planned_duration_min": original_duration_min,
        "planned_load": (rec.original_tss * 10.0).round() / 10.0,
        "planned_tss": rec.original_tss,
        "planned_duration_sec": rec.original_duration_sec
    })
    .to_string();
    let after = serde_json::json!({
        "date": original_date,
        "title": after_title,
        "intensity": after_intensity,
        "planned_duration_min": recommended_duration_min,
        "planned_load": (rec.recommended_tss * 10.0).round() / 10.0,
        "planned_tss": rec.recommended_tss,
        "planned_duration_sec": rec.recommended_duration_sec
    })
    .to_string();
    ProposalDiff {
        diff_id: format!("diff-{}", Uuid::new_v4()),
        operation: op,
        plan_id: rec.plan_id.clone(),
        plan_priority: rec.plan_priority,
        session_id: Some(rec.workout_id.clone()),
        before: Some(before),
        after: Some(after),
        summary: rec.reason.clone(),
    }
}

fn parse_date(raw: &str, field: &str) -> Result<NaiveDate, SyncError> {
    validate_date_str(raw.trim()).map_err(|_| SyncError::Validation {
        field: field.to_owned(),
        code: "invalid_date".to_owned(),
        message: format!("{field} must match YYYY-MM-DD"),
    })
}

fn parse_hour(hhmm: &str) -> Option<u32> {
    let (h, _) = hhmm.trim().split_once(':')?;
    let hour = h.parse::<u32>().ok()?;
    (hour < 24).then_some(hour)
}

fn parse_hhmm(hhmm: &str, fallback_hour: u32) -> NaiveTime {
    NaiveTime::parse_from_str(hhmm.trim(), "%H:%M")
        .ok()
        .or_else(|| NaiveTime::from_hms_opt(fallback_hour, 0, 0))
        .unwrap_or(NaiveTime::MIN)
}

fn next_occurrence_utc(
    now_utc: DateTime<Utc>,
    tz: Tz,
    hhmm: &str,
    fallback_hour: u32,
) -> DateTime<Utc> {
    let local_now = now_utc.with_timezone(&tz);
    let target_time = parse_hhmm(hhmm, fallback_hour);
    let today_local = local_now.date_naive();
    let candidate_date = if local_now.time() < target_time {
        today_local
    } else {
        today_local + Duration::days(1)
    };
    let naive = candidate_date.and_time(target_time);
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(dt) => dt.with_timezone(&Utc),
        LocalResult::Ambiguous(first, _) => first.with_timezone(&Utc),
        LocalResult::None => (naive + Duration::hours(1)).and_utc(),
    }
}

const fn band_label(band: ReadinessBand) -> &'static str {
    match band {
        ReadinessBand::Ready => "ready",
        ReadinessBand::Caution => "caution",
        ReadinessBand::Rest => "rest",
    }
}

const fn workout_intensity_wire(intensity: switchback_domain::WorkoutIntensity) -> &'static str {
    use switchback_domain::WorkoutIntensity;
    match intensity {
        WorkoutIntensity::Recovery => "recovery",
        WorkoutIntensity::Easy => "easy",
        WorkoutIntensity::Moderate => "moderate",
        WorkoutIntensity::Tempo => "tempo",
        WorkoutIntensity::Threshold => "threshold",
        WorkoutIntensity::Vo2Max => "vo2_max",
        WorkoutIntensity::Strength => "strength",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use switchback_domain::{AuthMode, UserId};

    #[test]
    fn test_resolve_sync_date_range_defaults_and_limits() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let (s, e) = resolve_sync_date_range(&TriggerSyncRequest::default(), today).unwrap();
        assert_eq!(e, today);
        assert_eq!(s, NaiveDate::from_ymd_opt(2026, 12, 25).unwrap());

        let too_wide = TriggerSyncRequest {
            start_date: Some("2026-01-01".to_owned()),
            end_date: Some("2026-12-31".to_owned()),
            ..TriggerSyncRequest::default()
        };
        assert!(matches!(
            resolve_sync_date_range(&too_wide, today),
            Err(SyncError::Validation { .. })
        ));
    }

    #[test]
    fn test_cron_slot_timezone_matching_and_dedup() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 11, 5, 0).unwrap();
        // 11:05 UTC == 04:05 America/Denver (MST, UTC-7).
        let mut user = User::new_with_defaults(
            UserId::new("u1").unwrap(),
            "u1@example.com",
            "Alex".to_owned(),
            AuthMode::Firebase,
            now,
        );
        user.profile.timezone = "America/Denver".to_owned();
        user.settings.morning_sync_time = "04:00".to_owned();
        user.settings.evening_sync_time = "20:00".to_owned();
        user.settings.auto_sync_enabled = true;

        assert!(is_user_due_for_cron_slot(&user, CronSlot::Morning, now));
        assert!(!is_user_due_for_cron_slot(&user, CronSlot::Evening, now));

        user.last_cron_slot = Some("2026-12-31T04".to_owned());
        assert!(!is_user_due_for_cron_slot(&user, CronSlot::Morning, now));

        let (next_m, next_e) = next_sync_instants(now, Tz::America__Denver, "04:00", "20:00");
        assert!(next_m > now);
        assert!(next_e > now);
        assert!(next_e < next_m);
    }

    #[test]
    fn test_job_cursor_roundtrip_and_invalid_rejected() {
        let cur = SyncJobCursor {
            started_at: Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap(),
            id: "job-123".to_owned(),
        };
        let encoded = encode_job_cursor(&cur);
        assert_eq!(decode_job_cursor(&encoded).unwrap(), cur);
        assert!(decode_job_cursor("!!!").is_err());
    }

    #[test]
    fn test_cron_slot_auto_and_hourly_match_per_user_timezone() {
        assert_eq!(parse_cron_slot("auto").unwrap(), CronSlot::Auto);
        assert_eq!(parse_cron_slot("hourly").unwrap(), CronSlot::Auto);
        assert_eq!(CronSlot::Auto.as_str(), "auto");

        // 13:00 UTC == 20:00 Asia/Jakarta (UTC+7) and 06:00 America/Denver (UTC-7).
        let now = Utc.with_ymd_and_hms(2027, 1, 1, 13, 0, 0).unwrap();
        let mut jakarta = User::new_with_defaults(
            UserId::new("u-jkt").unwrap(),
            "jkt@example.com",
            "Jkt".to_owned(),
            AuthMode::Firebase,
            now,
        );
        jakarta.profile.timezone = "Asia/Jakarta".to_owned();
        jakarta.settings.morning_sync_time = "04:00".to_owned();
        jakarta.settings.evening_sync_time = "20:00".to_owned();
        jakarta.settings.auto_sync_enabled = true;

        let mut denver = jakarta.clone();
        denver.uid = UserId::new("u-den").unwrap();
        denver.profile.timezone = "America/Denver".to_owned();
        denver.settings.morning_sync_time = "06:00".to_owned();

        assert_eq!(
            matching_trigger_for_cron_slot(&jakarta, CronSlot::Auto, now),
            Some(SyncTrigger::CronEvening)
        );
        assert_eq!(
            matching_trigger_for_cron_slot(&denver, CronSlot::Auto, now),
            Some(SyncTrigger::CronMorning)
        );

        jakarta.last_cron_slot = Some("2027-01-01T20".to_owned());
        assert_eq!(
            matching_trigger_for_cron_slot(&jakarta, CronSlot::Auto, now),
            None
        );
    }
}
