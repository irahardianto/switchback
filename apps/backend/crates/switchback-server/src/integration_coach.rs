//! Coach tool adapter and compact comparison formatting helpers for [`crate::integration`].

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use switchback_domain::{
    Clock, PlanId, PlanPriority, PlannedWorkout, Proposal, ProposalDiff, ProposalDiffOp,
    ProposalId, ProposalStatus, ProposalTrigger, SportCategory, UserId,
};
use switchback_engine::{
    MetricDelta, PeriodDeltas, PeriodSnapshot, SportVolumeSummary, TrainingComparisons,
    format_coach_history_digest,
};

use crate::features::auth::AuthService;
use crate::features::coach::{
    AcceptProposalOutcome, CoachError, CoachToolsPort, CoachUserContext, CreateProposalToolInput,
    ProposalCardDto, proposal_card_from_domain,
};
use crate::features::plans::models::{ListPlansQuery, ScheduleQuery};
use crate::features::plans::{PlansRepo, PlansService};
use crate::features::proposals::{ProposalResponse, ProposalsError, ProposalsService};
use crate::features::readiness::ReadinessService;
use crate::features::readiness::models::OverviewQuery;
use crate::features::telemetry::models::ActivitiesQuery;
use crate::features::telemetry::{ComparisonsQuery, TelemetryError, TelemetryService};

/// Cross-slice [`CoachToolsPort`] adapter bridging auth, readiness, telemetry, plans, and proposals.
pub(super) struct CoachToolsAdapter {
    pub(super) auth: Arc<AuthService>,
    pub(super) readiness: Arc<ReadinessService>,
    pub(super) telemetry: Arc<TelemetryService>,
    pub(super) plans: Arc<PlansService>,
    pub(super) plans_repo: Arc<dyn PlansRepo>,
    pub(super) proposals: Arc<ProposalsService>,
    pub(super) clock: Arc<dyn Clock>,
}

#[async_trait]
impl CoachToolsPort for CoachToolsAdapter {
    async fn get_user_context(&self, uid: &UserId) -> Result<CoachUserContext, CoachError> {
        let user = self
            .auth
            .get_user_by_uid(uid)
            .await
            .map_err(|err| CoachError::Internal(err.into()))?;
        let mut ctx = CoachUserContext::default();
        if let Some(u) = user {
            ctx.persona = u.settings.coach_persona;
            ctx.recovery_sensitivity = u.settings.recovery_sensitivity;
            ctx.timezone = u.profile.timezone;
            ctx.llm_provider_preference = u.settings.llm_provider_preference;
            ctx.llm_model_override = u.settings.llm_model;
        }
        if let Ok(overview) = self
            .readiness
            .get_overview(uid, &OverviewQuery::default())
            .await
        {
            ctx.readiness_summary = Some(format!(
                "Score {} ({:?}), ACWR {:?}",
                overview.score, overview.status, overview.training_load.acwr
            ));
            ctx.athlete_ctl = overview.training_load.ctl;
            ctx.athlete_atl = overview.training_load.atl;
            ctx.active_life_events = overview
                .active_life_events
                .into_iter()
                .map(|e| (e.kind, e.title))
                .collect();
        }
        if let Ok(plans_resp) = self
            .plans
            .list_plans(
                uid,
                &ListPlansQuery {
                    status: Some("active".to_owned()),
                    kind: None,
                },
            )
            .await
        {
            let summary = plans_resp
                .items
                .iter()
                .map(|p| format!("{} ({:?}, {:?})", p.title, p.priority, p.kind))
                .collect::<Vec<_>>()
                .join("; ");
            if !summary.is_empty() {
                ctx.active_plans_summary = Some(summary);
            }
            ctx.prior_weekly_load = plans_resp
                .items
                .iter()
                .filter_map(|p| p.weekly_target_load)
                .sum::<f64>()
                .max(120.0);
        }
        match self
            .telemetry
            .get_comparisons_report(
                uid,
                &ComparisonsQuery {
                    as_of_date: None,
                    years: Some(5),
                    sport: None,
                },
            )
            .await
        {
            Ok(report) => {
                ctx.training_history_digest = format_coach_history_digest(&report);
            }
            Err(err) => {
                tracing::warn!(
                    operation = "coach_get_user_context",
                    uid = %uid,
                    error = %err,
                    "failed to compute training history digest; continuing without digest"
                );
            }
        }
        Ok(ctx)
    }

    async fn get_readiness_summary(
        &self,
        uid: &UserId,
        date: Option<&str>,
    ) -> Result<Value, CoachError> {
        let resp = self
            .readiness
            .get_overview(
                uid,
                &OverviewQuery {
                    date: date.map(str::to_owned),
                },
            )
            .await
            .map_err(|err| CoachError::Internal(err.into()))?;
        serde_json::to_value(resp).map_err(|err| CoachError::Internal(err.into()))
    }

    async fn list_recent_activities(
        &self,
        uid: &UserId,
        limit: u32,
        sport: Option<&str>,
    ) -> Result<Value, CoachError> {
        let resp = self
            .telemetry
            .list_activities(
                uid,
                &ActivitiesQuery {
                    start_date: None,
                    end_date: None,
                    sport: sport.map(str::to_owned),
                    q: None,
                    limit: Some(limit.clamp(1, 50)),
                    cursor: None,
                },
            )
            .await
            .map_err(|err| CoachError::Internal(err.into()))?;
        serde_json::to_value(resp).map_err(|err| CoachError::Internal(err.into()))
    }

    async fn get_active_plans(
        &self,
        uid: &UserId,
        status: Option<&str>,
    ) -> Result<Value, CoachError> {
        let resp = self
            .plans
            .list_plans(
                uid,
                &ListPlansQuery {
                    status: status
                        .map(str::to_owned)
                        .or_else(|| Some("active".to_owned())),
                    kind: None,
                },
            )
            .await
            .map_err(|err| CoachError::Internal(err.into()))?;
        serde_json::to_value(resp).map_err(|err| CoachError::Internal(err.into()))
    }

    async fn get_unified_schedule(
        &self,
        uid: &UserId,
        start_date: &str,
        end_date: &str,
    ) -> Result<Value, CoachError> {
        let resp = self
            .plans
            .get_schedule(
                uid,
                &ScheduleQuery {
                    start_date: Some(start_date.to_owned()),
                    end_date: Some(end_date.to_owned()),
                },
            )
            .await
            .map_err(|err| CoachError::Internal(err.into()))?;
        serde_json::to_value(resp).map_err(|err| CoachError::Internal(err.into()))
    }

    async fn create_proposal(
        &self,
        uid: &UserId,
        input: CreateProposalToolInput,
    ) -> Result<ProposalCardDto, CoachError> {
        let now = self.clock.now_utc();
        let prop_id = ProposalId::generate();
        let mut affected_plan_ids: Vec<PlanId> = Vec::new();
        let mut diffs = Vec::with_capacity(input.diffs.len());
        for (idx, d) in input.diffs.into_iter().enumerate() {
            if !affected_plan_ids.contains(&d.plan_id) {
                affected_plan_ids.push(d.plan_id.clone());
            }
            let existing_workout = match &d.session_id {
                Some(sid) => self.plans_repo.get_workout(uid, sid).await.ok().flatten(),
                None => None,
            };
            let plan_priority = match existing_workout.as_ref() {
                Some(w) => w.plan_priority,
                None => self
                    .plans_repo
                    .get_plan(uid, &d.plan_id)
                    .await
                    .ok()
                    .flatten()
                    .map_or(PlanPriority::Primary, |p| p.priority),
            };
            diffs.push(build_coach_proposal_diff(
                idx,
                d,
                plan_priority,
                existing_workout.as_ref(),
            ));
        }
        let proposal = Proposal {
            id: prop_id,
            status: ProposalStatus::Pending,
            trigger: ProposalTrigger::Coach,
            decision_layer: input.decision_layer,
            recommended_action: input.recommended_action,
            title: input.title,
            situational_brief: input.situational_brief,
            rationale: input.rationale,
            overtraining_risk: 0.65,
            missed_key_session: 0.15,
            schedule_conflict: 0.30,
            confidence: 0.82,
            affected_plan_ids,
            diffs,
            sync_job_id: None,
            life_event_id: None,
            conversation_id: Some(input.conversation_id),
            idempotency_token: format!("coach-{}", uuid::Uuid::new_v4()),
            decision_note: None,
            decided_at: None,
            expires_at: now + chrono::Duration::hours(48),
            version: 1,
            created_at: now,
            updated_at: now,
        };
        let saved = self
            .proposals
            .create_proposal(uid, proposal)
            .await
            .map_err(|err| CoachError::Internal(err.into()))?;
        Ok(proposal_card_from_domain(&saved))
    }

    async fn accept_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        note: Option<String>,
    ) -> Result<AcceptProposalOutcome, CoachError> {
        let resp = self
            .proposals
            .accept_proposal(uid, proposal_id.as_str(), note, None)
            .await
            .map_err(map_proposals_err)?;
        Ok(AcceptProposalOutcome {
            proposal: proposal_response_to_card(resp.proposal),
            updated_plan_ids: resp.updated_plan_ids,
            updated_session_ids: resp.updated_session_ids,
        })
    }

    async fn dismiss_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        reason: Option<String>,
    ) -> Result<ProposalCardDto, CoachError> {
        let resp = self
            .proposals
            .dismiss_proposal(uid, proposal_id.as_str(), reason)
            .await
            .map_err(map_proposals_err)?;
        Ok(proposal_response_to_card(resp))
    }

    async fn get_training_comparisons(
        &self,
        uid: &UserId,
        as_of_date: Option<&str>,
        years: Option<u32>,
        sport: Option<&str>,
    ) -> Result<Value, CoachError> {
        let clamped_years = years.map(|y| y.clamp(1, 5));
        let report = self
            .telemetry
            .get_comparisons_report(
                uid,
                &ComparisonsQuery {
                    as_of_date: as_of_date.map(str::to_owned),
                    years: clamped_years,
                    sport: sport.map(str::to_owned),
                },
            )
            .await
            .map_err(|err| match err {
                TelemetryError::BadRequest(msg) => CoachError::BadRequest(msg),
                other => CoachError::Internal(other.into()),
            })?;
        Ok(format_compact_comparisons(&report))
    }
}

/// Safe ceiling keeping serialized tool output inside `wrap_untrusted_data("tool_output", ..., 4_000)`.
pub(super) const MAX_COMPACT_COMPARISONS_CHARS: usize = 3_600;

fn secs_to_hours(secs: i64) -> f64 {
    // ALLOW: training durations in seconds fit cleanly inside f64's 53-bit exact mantissa.
    #[allow(clippy::cast_precision_loss)]
    let f = secs as f64;
    f / 3_600.0
}

fn round1(value: f64) -> Option<f64> {
    value.is_finite().then(|| (value * 10.0).round() / 10.0)
}

fn round2(value: f64) -> Option<f64> {
    value.is_finite().then(|| (value * 100.0).round() / 100.0)
}

fn round1_opt(value: Option<f64>) -> Option<f64> {
    value.and_then(round1)
}

fn insert_opt_f64(map: &mut serde_json::Map<String, Value>, key: &str, value: Option<f64>) {
    if let Some(v) = value.filter(|x| x.is_finite()) {
        map.insert(key.to_owned(), json!(v));
    }
}

fn insert_opt_i64(map: &mut serde_json::Map<String, Value>, key: &str, value: Option<i64>) {
    if let Some(v) = value {
        map.insert(key.to_owned(), json!(v));
    }
}

fn compact_sport_code(sport: SportCategory) -> &'static str {
    match sport {
        SportCategory::Running => "run",
        SportCategory::Cycling => "bike",
        SportCategory::Swimming => "swim",
        SportCategory::Triathlon => "tri",
        SportCategory::Strength => "str",
        SportCategory::Other => "oth",
    }
}

fn compact_sports(items: &[SportVolumeSummary]) -> Value {
    let mut map = serde_json::Map::new();
    for item in items.iter().filter(|s| s.sessions > 0) {
        let mut entry = serde_json::Map::new();
        entry.insert("s".to_owned(), json!(item.sessions));
        insert_opt_f64(&mut entry, "h", round1(secs_to_hours(item.duration_sec)));
        insert_opt_f64(&mut entry, "km", round1(item.distance_m / 1_000.0));
        insert_opt_f64(&mut entry, "tss", round1(item.total_tss));
        map.insert(
            compact_sport_code(item.sport).to_owned(),
            Value::Object(entry),
        );
    }
    Value::Object(map)
}

fn compact_snapshot(snap: &PeriodSnapshot, include_sports: bool, essential_only: bool) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("lbl".to_owned(), json!(snap.label));
    if !snap.has_data {
        m.insert("empty".to_owned(), json!(true));
        return Value::Object(m);
    }
    m.insert("sess".to_owned(), json!(snap.total_sessions));
    insert_opt_f64(&mut m, "h", round1(secs_to_hours(snap.total_duration_sec)));
    insert_opt_f64(&mut m, "km", round1(snap.total_distance_m / 1_000.0));
    insert_opt_f64(&mut m, "tss", round1(snap.load.total_tss));
    insert_opt_f64(&mut m, "end_ctl", round1_opt(snap.load.end_ctl));
    insert_opt_f64(&mut m, "hrv", round1_opt(snap.wellness.avg_hrv_ms));
    insert_opt_f64(&mut m, "rhr", round1_opt(snap.wellness.avg_rhr_bpm));
    insert_opt_f64(&mut m, "vdot", round1_opt(snap.benchmarks.best_vdot));
    insert_opt_i64(&mut m, "ftp", snap.benchmarks.best_ftp_watts);
    if !essential_only {
        insert_opt_f64(&mut m, "avg_ctl", round1_opt(snap.load.avg_ctl));
        insert_opt_f64(
            &mut m,
            "sleep_h",
            snap.wellness
                .avg_sleep_sec
                .and_then(|s| round2(s / 3_600.0)),
        );
        insert_opt_f64(
            &mut m,
            "vo2_r",
            round1_opt(snap.wellness.avg_vo2_max_running),
        );
        insert_opt_f64(
            &mut m,
            "vo2_b",
            round1_opt(snap.wellness.avg_vo2_max_cycling),
        );
        insert_opt_f64(
            &mut m,
            "css",
            round1_opt(snap.benchmarks.best_css_sec_per_100m),
        );
    }
    if include_sports && !snap.by_sport.is_empty() {
        m.insert("sports".to_owned(), compact_sports(&snap.by_sport));
    }
    Value::Object(m)
}

fn push_delta(map: &mut serde_json::Map<String, Value>, key: &str, delta: MetricDelta, scale: f64) {
    let mut entry = serde_json::Map::new();
    insert_opt_f64(&mut entry, "abs", delta.abs.and_then(|v| round1(v / scale)));
    insert_opt_f64(&mut entry, "pct", round1_opt(delta.pct));
    if !entry.is_empty() {
        map.insert(key.to_owned(), Value::Object(entry));
    }
}

fn compact_deltas(d: &PeriodDeltas, essential_only: bool) -> Value {
    let mut m = serde_json::Map::new();
    push_delta(&mut m, "sess", d.sessions, 1.0);
    push_delta(&mut m, "h", d.duration_sec, 3_600.0);
    push_delta(&mut m, "km", d.distance_m, 1_000.0);
    push_delta(&mut m, "tss", d.total_tss, 1.0);
    push_delta(&mut m, "end_ctl", d.end_ctl, 1.0);
    push_delta(&mut m, "hrv", d.avg_hrv_ms, 1.0);
    push_delta(&mut m, "rhr", d.avg_rhr_bpm, 1.0);
    push_delta(&mut m, "vdot", d.best_vdot, 1.0);
    push_delta(&mut m, "ftp", d.best_ftp_watts, 1.0);
    if !essential_only {
        push_delta(&mut m, "elev_m", d.elevation_gain_m, 1.0);
        push_delta(&mut m, "avg_ctl", d.avg_ctl, 1.0);
        push_delta(&mut m, "days", d.active_days, 1.0);
        push_delta(&mut m, "sleep_h", d.avg_sleep_sec, 3_600.0);
        push_delta(&mut m, "sleep_sc", d.avg_sleep_score, 1.0);
        push_delta(&mut m, "vo2_r", d.avg_vo2_max_running, 1.0);
        push_delta(&mut m, "vo2_b", d.avg_vo2_max_cycling, 1.0);
        push_delta(&mut m, "css", d.best_css_sec_per_100m, 1.0);
    }
    Value::Object(m)
}

#[derive(Clone, Copy)]
struct CompactRollupLevel {
    current_sports: bool,
    year_sports: bool,
    essential_only: bool,
    max_years: usize,
}

fn build_compact_rollup(report: &TrainingComparisons, level: CompactRollupLevel) -> Value {
    let year_cap = usize::try_from(report.years)
        .unwrap_or(5)
        .min(level.max_years);
    let ytd_series: Vec<Value> = report
        .ytd
        .series
        .iter()
        .take(year_cap)
        .enumerate()
        .map(|(idx, s)| compact_snapshot(s, level.current_sports && idx == 0, level.essential_only))
        .collect();
    let years: Vec<Value> = report
        .calendar_years
        .iter()
        .take(year_cap)
        .map(|s| compact_snapshot(s, level.year_sports, level.essential_only))
        .collect();
    let mut ytd = serde_json::Map::new();
    ytd.insert("series".to_owned(), Value::Array(ytd_series));
    if let Some(ref d) = report.ytd.vs_prior_year {
        ytd.insert("vs_yoy".to_owned(), compact_deltas(d, level.essential_only));
    }
    let mut root = serde_json::Map::new();
    root.insert("as_of".to_owned(), json!(report.as_of_date.to_string()));
    root.insert("years".to_owned(), json!(report.years));
    if let Some(sport) = report.sport {
        root.insert("sport".to_owned(), json!(sport.as_str()));
    }
    root.insert(
        "cov".to_owned(),
        json!({
            "act_from": report.coverage.earliest_activity_date.map(|d| d.to_string()),
            "well_from": report.coverage.earliest_wellness_date.map(|d| d.to_string()),
            "acts": report.coverage.total_activities,
            "well_days": report.coverage.total_wellness_days,
            "yrs": report.coverage.years_covered,
        }),
    );
    root.insert(
        "mom".to_owned(),
        json!({
            "cur": compact_snapshot(&report.mom.current, level.current_sports, level.essential_only),
            "prev": compact_snapshot(&report.mom.previous_month, false, level.essential_only),
            "yoy_m": compact_snapshot(&report.mom.prior_year_month, false, level.essential_only),
            "vs_prev": compact_deltas(&report.mom.vs_previous_month, level.essential_only),
            "vs_yoy_m": compact_deltas(&report.mom.vs_prior_year_month, level.essential_only),
        }),
    );
    root.insert("ytd".to_owned(), Value::Object(ytd));
    root.insert("cal_years".to_owned(), Value::Array(years));
    Value::Object(root)
}

fn serialized_char_len(value: &Value) -> usize {
    serde_json::to_string(value).map_or(usize::MAX, |s| s.chars().count())
}

pub(super) fn format_compact_comparisons(report: &TrainingComparisons) -> Value {
    let year_count = usize::try_from(report.years).unwrap_or(5);
    let levels = [
        CompactRollupLevel {
            current_sports: true,
            year_sports: true,
            essential_only: false,
            max_years: year_count,
        },
        CompactRollupLevel {
            current_sports: true,
            year_sports: false,
            essential_only: false,
            max_years: year_count,
        },
        CompactRollupLevel {
            current_sports: true,
            year_sports: false,
            essential_only: true,
            max_years: year_count,
        },
        CompactRollupLevel {
            current_sports: false,
            year_sports: false,
            essential_only: true,
            max_years: year_count,
        },
    ];
    for level in levels {
        let candidate = build_compact_rollup(report, level);
        if serialized_char_len(&candidate) <= MAX_COMPACT_COMPARISONS_CHARS {
            return candidate;
        }
    }
    for cap in (1..year_count).rev() {
        let candidate = build_compact_rollup(
            report,
            CompactRollupLevel {
                current_sports: false,
                year_sports: false,
                essential_only: true,
                max_years: cap,
            },
        );
        if serialized_char_len(&candidate) <= MAX_COMPACT_COMPARISONS_CHARS {
            return candidate;
        }
    }
    build_compact_rollup(
        report,
        CompactRollupLevel {
            current_sports: false,
            year_sports: false,
            essential_only: true,
            max_years: 1,
        },
    )
}

pub(super) fn map_proposals_err(err: ProposalsError) -> CoachError {
    match err {
        ProposalsError::NotFound(msg) => CoachError::NotFound(msg),
        ProposalsError::Conflict(msg) => CoachError::Conflict(msg),
        ProposalsError::Validation(fe) => CoachError::Validation {
            field: fe.field,
            code: fe.code,
            message: fe.message,
        },
        ProposalsError::Storage(inner) => CoachError::Storage(inner),
        ProposalsError::Internal(inner) => CoachError::Internal(inner),
    }
}

fn proposal_response_to_card(p: ProposalResponse) -> ProposalCardDto {
    p
}

pub(super) fn build_coach_proposal_diff(
    idx: usize,
    diff: crate::features::coach::models::ProposalDiffInput,
    plan_priority: PlanPriority,
    existing_workout: Option<&PlannedWorkout>,
) -> ProposalDiff {
    let before = existing_workout.map(|w| {
        json!({
            "date": w.date.to_string(),
            "title": w.title,
            "intensity": w.intensity,
            "planned_duration_min": (w.planned_duration_sec.max(0) + 30) / 60,
            "planned_load": w.planned_tss,
        })
        .to_string()
    });
    let after_title = diff
        .title
        .clone()
        .or_else(|| existing_workout.map(|w| w.title.clone()))
        .unwrap_or_else(|| match diff.operation {
            ProposalDiffOp::SkipSession => "Rest / Skipped Session".to_owned(),
            ProposalDiffOp::AddSession => "New Planned Session".to_owned(),
            _ => "Modified Session".to_owned(),
        });
    let after_date = diff
        .target_date
        .clone()
        .or_else(|| existing_workout.map(|w| w.date.to_string()));
    let after_intensity = diff
        .intensity
        .or_else(|| existing_workout.map(|w| w.intensity));
    let after_duration_min = diff.planned_duration_min.or_else(|| {
        existing_workout.and_then(|w| u32::try_from((w.planned_duration_sec.max(0) + 30) / 60).ok())
    });
    let after_load = diff
        .planned_load
        .or_else(|| existing_workout.map(|w| w.planned_tss));
    let after_json = json!({
        "date": after_date,
        "title": after_title,
        "intensity": after_intensity,
        "planned_duration_min": after_duration_min,
        "planned_load": after_load,
    });
    ProposalDiff {
        diff_id: format!("diff-{}", idx + 1),
        operation: diff.operation,
        plan_id: diff.plan_id,
        plan_priority,
        session_id: diff.session_id,
        before,
        after: Some(after_json.to_string()),
        summary: diff.summary,
    }
}
