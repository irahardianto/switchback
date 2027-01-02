//! Pure date-range, cron-cadence, cursor, triage-input, and proposal construction logic (ZERO I/O).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Duration, LocalResult, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use switchback_ai::{PlannedSessionSummary, SyncTriageInput, SyncTriageResult};
use switchback_domain::{
    BACKFILL_HORIZON_PRESETS, BackfillState, BackfillStatus, DecisionLayer, PlannedWorkout,
    Proposal, ProposalDiff, ProposalDiffOp, ProposalStatus, ProposalTrigger, ReadinessBand,
    RecommendedAction, RecoverySensitivity, SyncCounts, SyncJobId, SyncTrigger, User,
    validate_date_str,
};
use switchback_engine::{ReadinessEvaluation, scale_recovery_budget};
use uuid::Uuid;

use crate::features::sync::error::SyncError;
use crate::features::sync::models::{BackfillAction, TriggerSyncRequest};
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
/// Frontend-chained historical backfill chunk size in inclusive days.
pub const HISTORICAL_CHUNK_DAYS: i64 = 60;
/// Scheduled cron background-assist historical chunk size in inclusive days.
pub const CRON_BACKFILL_CHUNK_DAYS: i64 = 30;
/// Chunks ending strictly earlier than `today - 7d` are treated as historical automatically.
pub const HISTORICAL_CUTOFF_DAYS: i64 = 7;
/// Historical chunks ending strictly earlier than `today - 30d` skip FIT downloads by default.
pub const HISTORICAL_FIT_SKIP_DAYS: i64 = 30;
/// Safety margin subtracted from HTTP request timeout before stopping cron backfill chip-away.
pub const CRON_TIME_BUDGET_MARGIN_SECS: u64 = 15;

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

/// Returns `true` when a sync chunk should run in historical backfill mode.
///
/// Automatically treats chunks ending strictly before `today - 7d` as historical so older data
/// never clobbers newer physiological baselines or emits stale readiness proposals.
#[must_use]
pub fn is_historical_sync(req_flag: Option<bool>, end_date: NaiveDate, today: NaiveDate) -> bool {
    req_flag.unwrap_or(false) || end_date < today - Duration::days(HISTORICAL_CUTOFF_DAYS)
}

/// Resolves whether FIT archives should be downloaded and parsed for a sync chunk.
///
/// Historical chunks ending strictly before `today - 30d` default to `false` unless explicitly
/// overridden by the caller.
#[must_use]
pub fn effective_include_fit_streams(
    explicit: Option<bool>,
    is_historical: bool,
    end_date: NaiveDate,
    today: NaiveDate,
) -> bool {
    match explicit {
        Some(val) => val,
        None if is_historical && end_date < today - Duration::days(HISTORICAL_FIT_SKIP_DAYS) => {
            false
        }
        None => true,
    }
}

/// Computes the number of inclusive `chunk_days`-wide historical chunks required to cover
/// `[target_date, cursor_date]`. Returns `0` when `cursor_date < target_date`.
#[must_use]
pub fn compute_backfill_chunks(
    cursor_date: NaiveDate,
    target_date: NaiveDate,
    chunk_days: i64,
) -> u32 {
    if cursor_date < target_date {
        return 0;
    }
    let step = chunk_days.max(1);
    let total_days = (cursor_date - target_date).num_days() + 1;
    let chunks = total_days.saturating_add(step - 1) / step;
    u32::try_from(chunks).unwrap_or(u32::MAX)
}

/// Configures, starts, or extends an athlete's progressive multi-year backfill state.
///
/// # Errors
/// Returns [`SyncError::BadRequest`] when `horizon_days` is not one of the canonical presets
/// `[42, 90, 365, 1095, 1825]`.
pub fn configure_backfill_state(
    existing: Option<&BackfillState>,
    horizon_days: u32,
    background_assist: Option<bool>,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<BackfillState, SyncError> {
    if !BACKFILL_HORIZON_PRESETS.contains(&horizon_days) {
        return Err(SyncError::BadRequest(format!(
            "horizon_days must be one of {BACKFILL_HORIZON_PRESETS:?}"
        )));
    }
    if horizon_days == INITIAL_SYNC_BACKFILL_DAYS {
        return Ok(configure_baseline_backfill(existing, today, now));
    }
    Ok(configure_extended_backfill(
        existing,
        horizon_days,
        background_assist,
        today,
        now,
    ))
}

fn configure_baseline_backfill(
    existing: Option<&BackfillState>,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> BackfillState {
    let target = today - Duration::days(i64::from(INITIAL_SYNC_BACKFILL_DAYS) - 1);
    let earliest_synced_date = existing.and_then(|s| s.earliest_synced_date);
    let status = if earliest_synced_date.is_some_and(|d| d <= target) {
        BackfillStatus::Completed
    } else {
        BackfillStatus::Idle
    };
    BackfillState {
        horizon_days: INITIAL_SYNC_BACKFILL_DAYS,
        status,
        backfill_target_date: target,
        backfill_cursor_date: None,
        background_assist: false,
        chunks_completed: 0,
        chunks_total: 0,
        activities_imported: existing.map_or(0, |s| s.activities_imported),
        wellness_days_imported: existing.map_or(0, |s| s.wellness_days_imported),
        earliest_synced_date,
        updated_at: now,
    }
}

fn configure_extended_backfill(
    existing: Option<&BackfillState>,
    horizon_days: u32,
    background_assist: Option<bool>,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> BackfillState {
    let target = today - Duration::days(i64::from(horizon_days) - 1);
    let earliest_synced_date = existing.and_then(|s| s.earliest_synced_date);
    let chunks_completed = existing.map_or(0, |s| s.chunks_completed);
    let default_cursor = today - Duration::days(i64::from(INITIAL_SYNC_BACKFILL_DAYS));
    let mut anchor_cursor = match earliest_synced_date {
        Some(earliest) if earliest <= today => earliest - Duration::days(1),
        _ => default_cursor,
    };
    if let Some(prev_cursor) = existing.and_then(|s| s.backfill_cursor_date) {
        anchor_cursor = anchor_cursor.min(prev_cursor);
    }

    let (status, backfill_cursor_date, chunks_total) = if anchor_cursor < target {
        (BackfillStatus::Completed, None, chunks_completed)
    } else {
        let remaining = compute_backfill_chunks(anchor_cursor, target, HISTORICAL_CHUNK_DAYS);
        (
            BackfillStatus::InProgress,
            Some(anchor_cursor),
            chunks_completed.saturating_add(remaining),
        )
    };
    BackfillState {
        horizon_days,
        status,
        backfill_target_date: target,
        backfill_cursor_date,
        background_assist: background_assist.unwrap_or(true),
        chunks_completed,
        chunks_total,
        activities_imported: existing.map_or(0, |s| s.activities_imported),
        wellness_days_imported: existing.map_or(0, |s| s.wellness_days_imported),
        earliest_synced_date,
        updated_at: now,
    }
}

/// Applies a pause/resume/cancel lifecycle action and/or `background_assist` flag update.
///
/// # Errors
/// Returns [`SyncError::BadRequest`] when both inputs are `None`, or [`SyncError::Conflict`] on
/// invalid lifecycle transitions.
pub fn apply_backfill_action(
    existing: &BackfillState,
    action: Option<BackfillAction>,
    background_assist: Option<bool>,
    now: DateTime<Utc>,
) -> Result<BackfillState, SyncError> {
    if action.is_none() && background_assist.is_none() {
        return Err(SyncError::BadRequest(
            "At least one of action or background_assist must be provided.".to_owned(),
        ));
    }
    let mut next = existing.clone();
    if let Some(act) = action {
        apply_lifecycle_action(&mut next, act)?;
    }
    if next.status == BackfillStatus::Cancelled {
        next.background_assist = false;
    } else if let Some(assist) = background_assist {
        next.background_assist = assist;
    }
    next.updated_at = now;
    Ok(next)
}

fn apply_lifecycle_action(
    state: &mut BackfillState,
    action: BackfillAction,
) -> Result<(), SyncError> {
    match (action, state.status) {
        (BackfillAction::Pause, BackfillStatus::InProgress) => {
            state.status = BackfillStatus::Paused;
            Ok(())
        }
        (BackfillAction::Pause, BackfillStatus::Paused)
        | (BackfillAction::Resume, BackfillStatus::InProgress)
        | (BackfillAction::Cancel, BackfillStatus::Cancelled) => Ok(()),
        (BackfillAction::Resume, BackfillStatus::Paused) => {
            let can_resume = state
                .backfill_cursor_date
                .is_some_and(|c| c >= state.backfill_target_date);
            if !can_resume {
                return Err(SyncError::Conflict(
                    "Backfill has no remaining historical cursor to resume.".to_owned(),
                ));
            }
            state.status = BackfillStatus::InProgress;
            Ok(())
        }
        (BackfillAction::Cancel, BackfillStatus::InProgress | BackfillStatus::Paused) => {
            state.status = BackfillStatus::Cancelled;
            state.backfill_cursor_date = None;
            state.background_assist = false;
            Ok(())
        }
        _ => Err(SyncError::Conflict(
            "Requested backfill action is not valid for the current backfill status.".to_owned(),
        )),
    }
}

/// Advances backfill progress counters, earliest synced date, and cursor after a completed or
/// partial sync chunk.
#[must_use]
pub fn advance_backfill_state(
    state: &BackfillState,
    chunk_start: NaiveDate,
    chunk_end: NaiveDate,
    counts: &SyncCounts,
    now: DateTime<Utc>,
) -> BackfillState {
    let mut next = state.clone();
    next.earliest_synced_date = match next.earliest_synced_date {
        Some(existing) if existing <= chunk_start => Some(existing),
        _ => Some(chunk_start),
    };
    next.activities_imported = next
        .activities_imported
        .saturating_add(u64::try_from(counts.activities_upserted).unwrap_or(0));
    next.wellness_days_imported = next
        .wellness_days_imported
        .saturating_add(u64::try_from(counts.wellness_days_upserted).unwrap_or(0));

    if let Some(cursor) = next.backfill_cursor_date
        && chunk_start <= cursor
        && chunk_end >= cursor
    {
        let new_cursor = chunk_start - Duration::days(1);
        next.chunks_completed = next.chunks_completed.saturating_add(1);
        if new_cursor < next.backfill_target_date {
            next.status = BackfillStatus::Completed;
            next.backfill_cursor_date = None;
            next.chunks_total = next.chunks_completed;
        } else {
            next.backfill_cursor_date = Some(new_cursor);
            let remaining = compute_backfill_chunks(
                new_cursor,
                next.backfill_target_date,
                HISTORICAL_CHUNK_DAYS,
            );
            next.chunks_total = next
                .chunks_total
                .max(next.chunks_completed.saturating_add(remaining));
        }
    }
    next.updated_at = now;
    next
}

/// Returns the next inclusive 30-day `(start_date, end_date)` historical chunk for cron assist.
///
/// Returns `None` unless `status == InProgress`, `background_assist == true`, and
/// `backfill_cursor_date >= backfill_target_date`.
#[must_use]
pub fn next_cron_backfill_chunk(state: &BackfillState) -> Option<(NaiveDate, NaiveDate)> {
    if state.status != BackfillStatus::InProgress || !state.background_assist {
        return None;
    }
    let cursor = state.backfill_cursor_date?;
    if cursor < state.backfill_target_date {
        return None;
    }
    let chunk_start =
        (cursor - Duration::days(CRON_BACKFILL_CHUNK_DAYS - 1)).max(state.backfill_target_date);
    Some((chunk_start, cursor))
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

    #[test]
    fn test_is_historical_sync_and_effective_include_fit_streams() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        assert!(!is_historical_sync(None, today - Duration::days(7), today));
        assert!(is_historical_sync(None, today - Duration::days(8), today));
        assert!(is_historical_sync(Some(true), today, today));
        assert!(!is_historical_sync(Some(false), today, today));

        assert!(effective_include_fit_streams(None, false, today, today));
        assert!(effective_include_fit_streams(
            None,
            true,
            today - Duration::days(30),
            today
        ));
        assert!(!effective_include_fit_streams(
            None,
            true,
            today - Duration::days(31),
            today
        ));
        assert!(effective_include_fit_streams(
            Some(true),
            true,
            today - Duration::days(400),
            today
        ));
        assert!(!effective_include_fit_streams(
            Some(false),
            false,
            today,
            today
        ));
    }

    #[test]
    fn test_configure_backfill_state_rejects_invalid_and_handles_baseline() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();

        assert!(matches!(
            configure_backfill_state(None, 60, None, today, now),
            Err(SyncError::BadRequest(_))
        ));
        assert!(matches!(
            configure_backfill_state(None, 0, None, today, now),
            Err(SyncError::BadRequest(_))
        ));

        let idle_42 = configure_backfill_state(None, 42, Some(true), today, now).unwrap();
        assert_eq!(idle_42.status, BackfillStatus::Idle);
        assert!(!idle_42.background_assist);
        assert_eq!(idle_42.backfill_cursor_date, None);
        assert_eq!(idle_42.chunks_total, 0);

        // Baseline 42d with earliest_synced_date covering target reports Completed.
        let mut covered = idle_42;
        covered.earliest_synced_date = Some(today - Duration::days(41));
        let done_42 = configure_backfill_state(Some(&covered), 42, None, today, now).unwrap();
        assert_eq!(done_42.status, BackfillStatus::Completed);
    }

    #[test]
    fn test_configure_backfill_state_extended_presets_and_already_covered() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();

        for (horizon, expected_chunks) in [(90, 1), (365, 6), (1095, 18), (1825, 30)] {
            let state = configure_backfill_state(None, horizon, None, today, now).unwrap();
            assert_eq!(state.horizon_days, horizon);
            assert_eq!(state.status, BackfillStatus::InProgress);
            assert!(state.background_assist);
            assert_eq!(state.backfill_cursor_date, Some(today - Duration::days(42)));
            assert_eq!(
                state.backfill_target_date,
                today - Duration::days(i64::from(horizon) - 1)
            );
            assert_eq!(state.chunks_total, expected_chunks);
        }

        // Extending from already-synced 120d to 90d completes immediately.
        let mut deeper = configure_backfill_state(None, 365, None, today, now).unwrap();
        deeper.earliest_synced_date = Some(today - Duration::days(120));
        deeper.backfill_cursor_date = None;
        deeper.chunks_completed = 2;
        let shrunk = configure_backfill_state(Some(&deeper), 90, None, today, now).unwrap();
        assert_eq!(shrunk.status, BackfillStatus::Completed);
        assert_eq!(shrunk.backfill_cursor_date, None);
        assert_eq!(shrunk.chunks_total, 2);
    }

    #[test]
    fn test_apply_backfill_action_pause_resume_idempotency() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();
        let later = Utc.with_ymd_and_hms(2027, 1, 2, 10, 0, 0).unwrap();
        let active = configure_backfill_state(None, 365, Some(true), today, now).unwrap();

        assert!(matches!(
            apply_backfill_action(&active, None, None, later),
            Err(SyncError::BadRequest(_))
        ));

        let paused =
            apply_backfill_action(&active, Some(BackfillAction::Pause), None, later).unwrap();
        assert_eq!(paused.status, BackfillStatus::Paused);
        assert_eq!(paused.backfill_cursor_date, active.backfill_cursor_date);
        assert_eq!(
            apply_backfill_action(&paused, Some(BackfillAction::Pause), None, later)
                .unwrap()
                .status,
            BackfillStatus::Paused
        );

        let resumed =
            apply_backfill_action(&paused, Some(BackfillAction::Resume), Some(false), later)
                .unwrap();
        assert_eq!(resumed.status, BackfillStatus::InProgress);
        assert!(!resumed.background_assist);
        assert_eq!(
            apply_backfill_action(&resumed, Some(BackfillAction::Resume), None, later)
                .unwrap()
                .status,
            BackfillStatus::InProgress
        );
    }

    #[test]
    fn test_apply_backfill_action_cancel_and_completed_conflicts() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();
        let later = Utc.with_ymd_and_hms(2027, 1, 2, 10, 0, 0).unwrap();
        let active = configure_backfill_state(None, 365, Some(true), today, now).unwrap();

        // Cancel clears cursor and forces background_assist = false even if requested true.
        let cancelled =
            apply_backfill_action(&active, Some(BackfillAction::Cancel), Some(true), later)
                .unwrap();
        assert_eq!(cancelled.status, BackfillStatus::Cancelled);
        assert_eq!(cancelled.backfill_cursor_date, None);
        assert!(!cancelled.background_assist);
        for bad_action in [BackfillAction::Pause, BackfillAction::Resume] {
            assert!(matches!(
                apply_backfill_action(&cancelled, Some(bad_action), None, later),
                Err(SyncError::Conflict(_))
            ));
        }
        let recancelled =
            apply_backfill_action(&cancelled, Some(BackfillAction::Cancel), Some(true), later)
                .unwrap();
        assert_eq!(recancelled.status, BackfillStatus::Cancelled);
        assert!(!recancelled.background_assist);

        let mut completed = active;
        completed.status = BackfillStatus::Completed;
        for bad_action in [
            BackfillAction::Pause,
            BackfillAction::Resume,
            BackfillAction::Cancel,
        ] {
            assert!(matches!(
                apply_backfill_action(&completed, Some(bad_action), None, later),
                Err(SyncError::Conflict(_))
            ));
        }
    }

    #[test]
    fn test_advance_backfill_state_first_chunk() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();
        let start_state = configure_backfill_state(None, 90, Some(true), today, now).unwrap();
        let (cron_start, cron_end) = next_cron_backfill_chunk(&start_state).unwrap();
        assert_eq!(Some(cron_end), start_state.backfill_cursor_date);
        assert_eq!(
            (cron_end - cron_start).num_days() + 1,
            CRON_BACKFILL_CHUNK_DAYS
        );

        let after_first = advance_backfill_state(
            &start_state,
            cron_start,
            cron_end,
            &SyncCounts {
                activities_upserted: 12,
                wellness_days_upserted: 30,
                ..SyncCounts::default()
            },
            now,
        );
        assert_eq!(after_first.status, BackfillStatus::InProgress);
        assert_eq!(after_first.chunks_completed, 1);
        assert_eq!(after_first.activities_imported, 12);
        assert_eq!(after_first.wellness_days_imported, 30);
        assert_eq!(
            after_first.backfill_cursor_date,
            Some(cron_start - Duration::days(1))
        );
    }

    #[test]
    fn test_advance_backfill_state_completes_on_final_chunk() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();
        let start_state = configure_backfill_state(None, 90, Some(true), today, now).unwrap();
        let (cron_start, cron_end) = next_cron_backfill_chunk(&start_state).unwrap();
        let after_first = advance_backfill_state(
            &start_state,
            cron_start,
            cron_end,
            &SyncCounts {
                activities_upserted: 12,
                wellness_days_upserted: 30,
                ..SyncCounts::default()
            },
            now,
        );
        let (final_start, final_end) = next_cron_backfill_chunk(&after_first).unwrap();
        assert_eq!(final_start, start_state.backfill_target_date);
        assert_eq!(final_end, cron_start - Duration::days(1));

        let completed = advance_backfill_state(
            &after_first,
            final_start,
            final_end,
            &SyncCounts {
                activities_upserted: 8,
                wellness_days_upserted: 18,
                ..SyncCounts::default()
            },
            now,
        );
        assert_eq!(completed.status, BackfillStatus::Completed);
        assert_eq!(completed.backfill_cursor_date, None);
        assert_eq!(completed.chunks_completed, 2);
        assert_eq!(completed.chunks_total, 2);
        assert_eq!(completed.activities_imported, 20);
        assert_eq!(completed.wellness_days_imported, 48);
        assert_eq!(next_cron_backfill_chunk(&completed), None);
    }

    #[test]
    fn test_next_cron_backfill_chunk_guards_and_boundaries() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();
        let start_state = configure_backfill_state(None, 90, Some(true), today, now).unwrap();

        let mut no_assist = start_state.clone();
        no_assist.background_assist = false;
        assert_eq!(next_cron_backfill_chunk(&no_assist), None);

        let mut paused = start_state;
        paused.status = BackfillStatus::Paused;
        assert_eq!(next_cron_backfill_chunk(&paused), None);

        let target = paused.backfill_target_date;
        assert_eq!(
            compute_backfill_chunks(target - Duration::days(1), target, 60),
            0
        );
        assert_eq!(compute_backfill_chunks(target, target, 60), 1);
    }
}
