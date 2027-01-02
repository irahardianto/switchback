//! Pure validation, schedule merger, benchmark projection, and diff-application logic (ZERO I/O).

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike as _, Duration, NaiveDate, Utc};
use serde_json::Value;
use switchback_domain::{
    Activity, Benchmark, DailyWellness, GoalMetric, LifeEvent, MetricKey, PlanKind, PlanPriority,
    PlanStatus, PlannedWorkout, ProposalDiff, ProposalDiffOp, ProposalId, ReadinessBand,
    ReadinessStatus, RecoverySensitivity, SportCategory, TrainingPlan, WorkoutId, WorkoutIntensity,
    WorkoutStatus, WorkoutType, validate_date_str,
};
use switchback_engine::{
    DEFAULT_TARGET_SLEEP_SEC, DailyLoadPoint, LoadMetrics, ReadinessInput, compute_load_series,
    compute_strength_load_7d, derive_general_health_benchmarks, derive_running_benchmarks,
    derive_swimming_benchmarks, evaluate_readiness, life_event_score_penalty,
    scale_recovery_budget,
};

use crate::features::plans::error::PlansError;
use crate::features::plans::models::{
    GoalMetricDto, PlanBenchmarkItemDto, PlanBenchmarksResponse, PlansScheduleResponse,
    ScheduleCompletedActivityDto, ScheduleDayDto, ScheduleSessionDto, enum_to_wire, round_1dp,
};

/// Maximum inclusive span allowed on `GET /api/v1/plans/schedule`.
pub const MAX_SCHEDULE_SPAN_DAYS: i64 = 90;
/// Maximum allowlisted diff operations per proposal.
pub const MAX_PROPOSAL_DIFFS: usize = 50;
/// Warmup days fetched before schedule start for accurate baselines and ACWR.
pub const SCHEDULE_WARMUP_DAYS: i64 = 69;

/// Validates a `YYYY-MM-DD` field into [`NaiveDate`].
///
/// # Errors
/// Returns [`PlansError::Validation`] if malformed.
pub fn parse_date_field(field: &str, raw: &str) -> Result<NaiveDate, PlansError> {
    validate_date_str(raw.trim()).map_err(|_| PlansError::Validation {
        field: field.to_owned(),
        code: "invalid_date".to_owned(),
        message: format!("{field} must be formatted as YYYY-MM-DD"),
    })
}

/// Validates and parses a plan kind (`"date_bound"` or `"ongoing"`).
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `kind`.
pub fn parse_plan_kind(raw: &str) -> Result<PlanKind, PlansError> {
    match raw.trim() {
        "date_bound" => Ok(PlanKind::DateBound),
        "ongoing" => Ok(PlanKind::Ongoing),
        _ => Err(PlansError::Validation {
            field: "kind".to_owned(),
            code: "invalid_kind".to_owned(),
            message: "kind must be 'date_bound' or 'ongoing'".to_owned(),
        }),
    }
}

/// Validates and parses a plan priority (`"primary"` or `"supporting"`).
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `priority`.
pub fn parse_plan_priority(raw: &str) -> Result<PlanPriority, PlansError> {
    match raw.trim() {
        "primary" => Ok(PlanPriority::Primary),
        "supporting" => Ok(PlanPriority::Supporting),
        _ => Err(PlansError::Validation {
            field: "priority".to_owned(),
            code: "invalid_priority".to_owned(),
            message: "priority must be 'primary' or 'supporting'".to_owned(),
        }),
    }
}

/// Validates and parses a plan status (`active`, `paused`, `completed`, `archived`).
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `status`.
pub fn parse_plan_status(raw: &str) -> Result<PlanStatus, PlansError> {
    const MAP: &[(&str, PlanStatus)] = &[
        ("active", PlanStatus::Active),
        ("paused", PlanStatus::Paused),
        ("completed", PlanStatus::Completed),
        ("archived", PlanStatus::Archived),
    ];
    let trimmed = raw.trim();
    MAP.iter()
        .find_map(|(k, v)| (*k == trimmed).then_some(*v))
        .ok_or_else(|| PlansError::Validation {
            field: "status".to_owned(),
            code: "invalid_status".to_owned(),
            message: "status must be one of: active, paused, completed, archived".to_owned(),
        })
}

/// Validates and parses a sport category string.
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `sports`.
pub fn parse_sport_category(raw: &str) -> Result<SportCategory, PlansError> {
    const MAP: &[(&str, SportCategory)] = &[
        ("running", SportCategory::Running),
        ("cycling", SportCategory::Cycling),
        ("swimming", SportCategory::Swimming),
        ("triathlon", SportCategory::Triathlon),
        ("strength", SportCategory::Strength),
        ("other", SportCategory::Other),
    ];
    let trimmed = raw.trim();
    MAP.iter()
        .find_map(|(k, v)| (*k == trimmed).then_some(*v))
        .ok_or_else(|| PlansError::Validation {
            field: "sports".to_owned(),
            code: "invalid_sport".to_owned(),
            message: "sport must be one of: running, cycling, swimming, triathlon, strength, other"
                .to_owned(),
        })
}

/// Validates and parses a workout intensity string.
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `intensity`.
pub fn parse_workout_intensity(raw: &str) -> Result<WorkoutIntensity, PlansError> {
    const MAP: &[(&str, WorkoutIntensity)] = &[
        ("recovery", WorkoutIntensity::Recovery),
        ("easy", WorkoutIntensity::Easy),
        ("moderate", WorkoutIntensity::Moderate),
        ("tempo", WorkoutIntensity::Tempo),
        ("threshold", WorkoutIntensity::Threshold),
        ("vo2_max", WorkoutIntensity::Vo2Max),
        ("vo2max", WorkoutIntensity::Vo2Max),
        ("strength", WorkoutIntensity::Strength),
    ];
    let trimmed = raw.trim();
    MAP.iter()
        .find_map(|(k, v)| (*k == trimmed).then_some(*v))
        .ok_or_else(|| PlansError::Validation {
            field: "intensity".to_owned(),
            code: "invalid_intensity".to_owned(),
            message: "intensity must be one of: recovery, easy, moderate, tempo, threshold, vo2_max, strength".to_owned(),
        })
}

/// Validates and parses a workout status string (accepting both `"scheduled"` and `"planned"`).
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `status`.
pub fn parse_workout_status(raw: &str) -> Result<WorkoutStatus, PlansError> {
    match raw.trim() {
        "scheduled" => Ok(WorkoutStatus::Scheduled),
        "planned" => Ok(WorkoutStatus::Planned),
        "completed" => Ok(WorkoutStatus::Completed),
        "partial" => Ok(WorkoutStatus::Partial),
        "skipped" => Ok(WorkoutStatus::Skipped),
        "modified" => Ok(WorkoutStatus::Modified),
        "rest" => Ok(WorkoutStatus::Rest),
        _ => Err(PlansError::Validation {
            field: "status".to_owned(),
            code: "invalid_status".to_owned(),
            message: "status must be one of: scheduled, planned, completed, partial, skipped, modified, rest".to_owned(),
        }),
    }
}

/// Enforces cross-field invariants between `kind`, `start_date`, and `target_date`.
///
/// - `date_bound` REQUIRES `target_date >= start_date`.
/// - `ongoing` REQUIRES `target_date == None`.
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `target_date`.
pub fn validate_plan_kind_and_dates(
    kind: PlanKind,
    start_date: NaiveDate,
    target_date: Option<NaiveDate>,
) -> Result<(), PlansError> {
    match kind {
        PlanKind::DateBound => match target_date {
            None => Err(PlansError::Validation {
                field: "target_date".to_owned(),
                code: "required_for_date_bound".to_owned(),
                message: "target_date is required when kind is date_bound".to_owned(),
            }),
            Some(target) if target < start_date => Err(PlansError::Validation {
                field: "target_date".to_owned(),
                code: "target_before_start".to_owned(),
                message: "target_date must be greater than or equal to start_date".to_owned(),
            }),
            Some(_) => Ok(()),
        },
        PlanKind::Ongoing => {
            if target_date.is_some() {
                Err(PlansError::Validation {
                    field: "target_date".to_owned(),
                    code: "forbidden_for_ongoing".to_owned(),
                    message: "target_date must be null when kind is ongoing".to_owned(),
                })
            } else {
                Ok(())
            }
        }
    }
}

/// Validates a non-empty trimmed title with no control characters.
///
/// # Errors
/// Returns [`PlansError::Validation`] on `field`.
pub fn validate_bounded_text(
    field: &str,
    raw: &str,
    min_len: usize,
    max_len: usize,
    reject_control: bool,
) -> Result<String, PlansError> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count < min_len || count > max_len {
        return Err(PlansError::Validation {
            field: field.to_owned(),
            code: "length".to_owned(),
            message: format!("{field} must be between {min_len} and {max_len} characters"),
        });
    }
    if reject_control && trimmed.chars().any(char::is_control) {
        return Err(PlansError::Validation {
            field: field.to_owned(),
            code: "control_char".to_owned(),
            message: format!("{field} must not contain control characters"),
        });
    }
    Ok(trimmed.to_owned())
}

/// Validates optional positive finite weekly hours (`0.5..=40.0`).
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `weekly_target_hours`.
pub fn validate_weekly_hours(value: f64) -> Result<f64, PlansError> {
    if !value.is_finite() || !(0.5..=40.0).contains(&value) {
        return Err(PlansError::Validation {
            field: "weekly_target_hours".to_owned(),
            code: "range".to_owned(),
            message: "weekly_target_hours must be between 0.5 and 40.0".to_owned(),
        });
    }
    Ok(value)
}

/// Validates optional positive finite weekly load (`10.0..=2000.0`).
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `weekly_target_load`.
pub fn validate_weekly_load(value: f64) -> Result<f64, PlansError> {
    if !value.is_finite() || !(10.0..=2000.0).contains(&value) {
        return Err(PlansError::Validation {
            field: "weekly_target_load".to_owned(),
            code: "range".to_owned(),
            message: "weekly_target_load must be between 10.0 and 2000.0".to_owned(),
        });
    }
    Ok(value)
}

/// Validates a [`GoalMetricDto`] payload.
///
/// # Errors
/// Returns [`PlansError::Validation`] on field `goal_metric`.
pub fn validate_goal_metric(dto: GoalMetricDto) -> Result<GoalMetric, PlansError> {
    if dto.metric_type.trim().is_empty() || dto.unit.trim().is_empty() {
        return Err(PlansError::Validation {
            field: "goal_metric".to_owned(),
            code: "invalid_goal_metric".to_owned(),
            message: "goal_metric requires non-empty metric_type and unit".to_owned(),
        });
    }
    if !dto.target_value.is_finite() || dto.target_value <= 0.0 {
        return Err(PlansError::Validation {
            field: "goal_metric.target_value".to_owned(),
            code: "range".to_owned(),
            message: "goal_metric.target_value must be a positive finite number".to_owned(),
        });
    }
    Ok(GoalMetric {
        metric_type: dto.metric_type.trim().to_owned(),
        distance_label: dto.distance_label.map(|s| s.trim().to_owned()),
        target_value: dto.target_value,
        unit: dto.unit.trim().to_owned(),
    })
}

/// Resolves default Monday–Sunday week bounds in `today`'s calendar week and validates max 90-day span.
///
/// # Errors
/// Returns [`PlansError::Validation`] if dates are malformed, inverted, or exceed 90 days.
pub fn resolve_schedule_range(
    today: NaiveDate,
    start_raw: Option<&str>,
    end_raw: Option<&str>,
) -> Result<(NaiveDate, NaiveDate), PlansError> {
    let days_from_mon = i64::from(today.weekday().num_days_from_monday());
    let default_start = today - Duration::days(days_from_mon);
    let default_end = default_start + Duration::days(6);

    let start = match start_raw {
        Some(raw) => parse_date_field("start_date", raw)?,
        None => default_start,
    };
    let end = match end_raw {
        Some(raw) => parse_date_field("end_date", raw)?,
        None => match start_raw {
            Some(_) => start + Duration::days(6),
            None => default_end,
        },
    };

    if end < start {
        return Err(PlansError::Validation {
            field: "end_date".to_owned(),
            code: "end_before_start".to_owned(),
            message: "end_date must be greater than or equal to start_date".to_owned(),
        });
    }
    let inclusive_days = (end - start).num_days() + 1;
    if inclusive_days > MAX_SCHEDULE_SPAN_DAYS {
        return Err(PlansError::Validation {
            field: "end_date".to_owned(),
            code: "span_too_large".to_owned(),
            message: format!("schedule range must not exceed {MAX_SCHEDULE_SPAN_DAYS} days"),
        });
    }
    Ok((start, end))
}

/// Computes plan adherence percentage (`0.0..=100.0`) from non-rest sessions due on or before `today`.
#[must_use]
pub fn compute_adherence_pct(workouts: &[PlannedWorkout], today: NaiveDate) -> f64 {
    let mut due = 0_usize;
    let mut completed = 0_usize;
    for w in workouts {
        if w.date > today || w.status == WorkoutStatus::Rest {
            continue;
        }
        due += 1;
        if w.status == WorkoutStatus::Completed {
            completed += 1;
        } else if w.status == WorkoutStatus::Partial {
            completed += usize::from(w.adherence_score.unwrap_or(0.5) >= 0.5);
        }
    }
    if due == 0 {
        return 100.0;
    }
    // ALLOW: session counts are small.
    #[allow(clippy::cast_precision_loss)]
    let pct = (completed as f64) / (due as f64) * 100.0;
    round_1dp(pct.clamp(0.0, 100.0))
}

/// Computes plan progress percentage (`0.0..=100.0`) using timeline for `date_bound` or adherence for `ongoing`.
#[must_use]
pub fn compute_progress_pct(
    plan: &TrainingPlan,
    workouts: &[PlannedWorkout],
    today: NaiveDate,
) -> f64 {
    if plan.kind == PlanKind::DateBound
        && let Some(target) = plan.target_date
    {
        let total = (target - plan.start_date).num_days().max(1);
        let elapsed = (today - plan.start_date).num_days().clamp(0, total);
        // ALLOW: plan span days fit cleanly in f64.
        #[allow(clippy::cast_precision_loss)]
        let pct = (elapsed as f64) / (total as f64) * 100.0;
        return round_1dp(pct.clamp(0.0, 100.0));
    }
    if workouts.is_empty() {
        round_1dp(plan.progress_pct.clamp(0.0, 100.0))
    } else {
        compute_adherence_pct(workouts, today)
    }
}

/// Inputs bundled for building the unified multi-plan daily schedule.
pub struct ScheduleBuildInput<'a> {
    /// Inclusive window start date.
    pub start_date: NaiveDate,
    /// Inclusive window end date.
    pub end_date: NaiveDate,
    /// Active plans included in the unified schedule.
    pub active_plans: &'a [TrainingPlan],
    /// Workouts in `[start_date, end_date]`.
    pub workouts: &'a [PlannedWorkout],
    /// Wellness records covering `[start_date - warmup, end_date]`.
    pub wellness: &'a [DailyWellness],
    /// Activities covering `[start_date - warmup, end_date]`.
    pub activities: &'a [Activity],
    /// Active life events overlapping `[start_date, end_date]`.
    pub active_life_events: &'a [LifeEvent],
}

/// Merges all active plans, sessions, completed activities, and fatigue-scaled recovery budgets.
#[must_use]
pub fn build_unified_schedule(input: &ScheduleBuildInput<'_>) -> PlansScheduleResponse {
    let plan_by_id: BTreeMap<&str, &TrainingPlan> = input
        .active_plans
        .iter()
        .map(|p| (p.id.as_str(), p))
        .collect();

    let load_points = build_daily_load_points(input.wellness, input.activities);
    let load_series = compute_load_series(&load_points);
    let load_by_date: BTreeMap<NaiveDate, LoadMetrics> =
        load_series.into_iter().map(|m| (m.date, m)).collect();

    let target_weekly_load: f64 = input
        .active_plans
        .iter()
        .filter_map(|p| p.weekly_target_load.filter(|v| v.is_finite() && *v > 0.0))
        .sum();

    let mut days = Vec::new();
    let mut weekly_budget = 0.0_f64;
    let mut weekly_planned = 0.0_f64;
    let mut weekly_completed = 0.0_f64;

    let mut cursor = input.start_date;
    while cursor <= input.end_date {
        let day_out = build_schedule_day(
            cursor,
            input,
            &plan_by_id,
            load_by_date.get(&cursor),
            target_weekly_load,
        );
        weekly_budget += day_out.daily_budget_load;
        weekly_planned += day_out.planned_load;
        weekly_completed += day_out.completed_load;
        days.push(day_out);
        cursor += Duration::days(1);
    }

    PlansScheduleResponse {
        start_date: input.start_date,
        end_date: input.end_date,
        weekly_budget_load: round_1dp(weekly_budget),
        weekly_planned_load: round_1dp(weekly_planned),
        weekly_completed_load: round_1dp(weekly_completed),
        days,
    }
}

fn build_schedule_day(
    date: NaiveDate,
    input: &ScheduleBuildInput<'_>,
    plan_by_id: &BTreeMap<&str, &TrainingPlan>,
    load_metrics: Option<&LoadMetrics>,
    target_weekly_load: f64,
) -> ScheduleDayDto {
    let eval = evaluate_readiness(&ReadinessInput {
        as_of_date: date,
        wellness_history: input.wellness,
        load_metrics,
        target_sleep_sec: DEFAULT_TARGET_SLEEP_SEC,
        sensitivity: RecoverySensitivity::Balanced,
        strength_load_7d: compute_strength_load_7d(input.activities, date),
    });
    let day_events: Vec<LifeEvent> = input
        .active_life_events
        .iter()
        .filter(|e| e.active && e.start_date <= date && e.end_date >= date)
        .cloned()
        .collect();
    let event_penalty = life_event_score_penalty(&day_events);
    let readiness_score = round_i64((eval.score - event_penalty).clamp(0.0, 100.0));

    let mut day_workouts: Vec<PlannedWorkout> = input
        .workouts
        .iter()
        .filter(|w| w.date == date && plan_by_id.contains_key(w.plan_id.as_str()))
        .cloned()
        .collect();
    day_workouts.sort_by(|a, b| {
        a.plan_priority
            .rank()
            .cmp(&b.plan_priority.rank())
            .then_with(|| a.sort_order.cmp(&b.sort_order))
            .then_with(|| a.id.cmp(&b.id))
    });

    let base_daily_budget = if target_weekly_load > 0.0 {
        target_weekly_load / 7.0
    } else {
        eval.ctl.max(50.0)
    };
    let budget_plan = scale_recovery_budget(base_daily_budget, eval.band, eval.acwr, &day_workouts);

    let planned_load: f64 = day_workouts
        .iter()
        .filter(|w| !matches!(w.status, WorkoutStatus::Rest | WorkoutStatus::Skipped))
        .map(|w| w.planned_tss.max(0.0))
        .sum();

    let day_activities: Vec<&Activity> = input
        .activities
        .iter()
        .filter(|a| a.local_date == date)
        .collect();
    let completed_load: f64 = day_activities
        .iter()
        .filter_map(|a| a.training_load.filter(|v| v.is_finite() && *v > 0.0))
        .sum();

    let (has_conflict, conflict_reason) = detect_schedule_conflict(&ScheduleConflictInput {
        day_workouts: &day_workouts,
        band: eval.band,
        status: eval.status,
        readiness_score,
        planned_load,
        budget_plan: &budget_plan,
    });

    let sessions = map_schedule_sessions(&day_workouts, plan_by_id);
    let completed_activities = map_completed_activities(&day_activities);

    ScheduleDayDto {
        date,
        readiness_score,
        daily_budget_load: round_1dp(budget_plan.effective_budget_tss),
        planned_load: round_1dp(planned_load),
        completed_load: round_1dp(completed_load),
        has_conflict,
        conflict_reason,
        sessions,
        completed_activities,
    }
}

fn map_schedule_sessions(
    day_workouts: &[PlannedWorkout],
    plan_by_id: &BTreeMap<&str, &TrainingPlan>,
) -> Vec<ScheduleSessionDto> {
    day_workouts
        .iter()
        .map(|w| {
            let plan_title = plan_by_id
                .get(w.plan_id.as_str())
                .map_or_else(String::new, |p| p.title.clone());
            ScheduleSessionDto {
                plan_title,
                core: crate::features::plans::models::SessionCoreDto::from(w),
            }
        })
        .collect()
}

fn map_completed_activities(day_activities: &[&Activity]) -> Vec<ScheduleCompletedActivityDto> {
    day_activities
        .iter()
        .map(|a| ScheduleCompletedActivityDto {
            activity_id: a.id.as_str().to_owned(),
            name: a.name.clone(),
            sport: enum_to_wire(&a.sport_category),
            duration_min: (a.duration_sec.max(0) + 30) / 60,
            distance_m: a.distance_m,
            training_load: a.training_load.map(round_1dp),
            matched_session_id: a
                .matched_workout_id
                .as_ref()
                .map(|id| id.as_str().to_owned()),
        })
        .collect()
}

struct ScheduleConflictInput<'a> {
    day_workouts: &'a [PlannedWorkout],
    band: ReadinessBand,
    status: ReadinessStatus,
    readiness_score: i64,
    planned_load: f64,
    budget_plan: &'a switchback_engine::RecoveryBudgetPlan,
}

fn is_over_budget_multi_plan(
    planned_load: f64,
    budget_plan: &switchback_engine::RecoveryBudgetPlan,
    active_sessions: &[&PlannedWorkout],
) -> bool {
    let has_reduction =
        budget_plan.supporting_reduction_tss > 0.0 || budget_plan.primary_reduction_tss > 0.0;
    let has_primary = active_sessions
        .iter()
        .any(|w| w.plan_priority == PlanPriority::Primary);
    let has_supporting = active_sessions
        .iter()
        .any(|w| w.plan_priority == PlanPriority::Supporting);
    planned_load > budget_plan.effective_budget_tss * 1.15
        && has_reduction
        && has_primary
        && has_supporting
}

fn detect_schedule_conflict(input: &ScheduleConflictInput<'_>) -> (bool, Option<String>) {
    let ScheduleConflictInput {
        day_workouts,
        band,
        status,
        readiness_score,
        planned_load,
        budget_plan,
    } = *input;
    let strained = matches!(band, ReadinessBand::Caution | ReadinessBand::Rest)
        || matches!(
            status,
            ReadinessStatus::Caution | ReadinessStatus::Overreaching
        );
    if !strained {
        return (false, None);
    }

    let active_sessions: Vec<&PlannedWorkout> = day_workouts
        .iter()
        .filter(|w| !matches!(w.status, WorkoutStatus::Rest | WorkoutStatus::Skipped))
        .collect();
    let hard_sessions: Vec<&PlannedWorkout> = active_sessions
        .iter()
        .copied()
        .filter(|w| is_hard_session(w))
        .collect();
    let multi_plan_hard = has_multi_plan_hard_stack(&hard_sessions);
    let over_budget_multi_plan =
        is_over_budget_multi_plan(planned_load, budget_plan, &active_sessions);

    if multi_plan_hard || over_budget_multi_plan {
        let trim_note = if budget_plan.supporting_reduction_tss > 0.0 {
            format!(
                " Recommend trimming {:.0} TSS from Supporting plan(s) first.",
                budget_plan.supporting_reduction_tss
            )
        } else {
            String::new()
        };
        let reason = format!(
            "Two hard sessions stacked across Primary and Supporting plans while readiness is {} ({readiness_score}).{trim_note}",
            enum_to_wire(&status)
        );
        return (true, Some(reason));
    }

    (false, None)
}

fn has_multi_plan_hard_stack(hard_sessions: &[&PlannedWorkout]) -> bool {
    hard_sessions.len() >= 2
        && hard_sessions
            .iter()
            .any(|w| w.plan_priority == PlanPriority::Primary)
        && hard_sessions
            .iter()
            .any(|w| w.plan_priority == PlanPriority::Supporting)
}

fn is_hard_session(w: &PlannedWorkout) -> bool {
    matches!(
        w.intensity,
        WorkoutIntensity::Tempo | WorkoutIntensity::Threshold | WorkoutIntensity::Vo2Max
    ) || (w.intensity == WorkoutIntensity::Strength && w.planned_tss >= 40.0)
        || matches!(w.workout_type, WorkoutType::Race)
}

/// Borrowed inputs for [`compute_plan_benchmarks`].
pub struct PlanBenchmarksInput<'a> {
    /// Target training plan.
    pub plan: &'a TrainingPlan,
    /// Recent completed activities.
    pub activities: &'a [Activity],
    /// Recent daily wellness snapshots.
    pub wellness: &'a [DailyWellness],
    /// Latest persisted benchmark snapshots.
    pub latest_benchmarks: &'a [Benchmark],
    /// Current local calendar date.
    pub today: NaiveDate,
    /// UTC timestamp stamped onto the response.
    pub computed_at: DateTime<Utc>,
}

/// Computes deterministic plan benchmarks and goal projection via `switchback-engine`.
#[must_use]
pub fn compute_plan_benchmarks(input: &PlanBenchmarksInput<'_>) -> PlanBenchmarksResponse {
    let PlanBenchmarksInput {
        plan,
        activities,
        wellness,
        latest_benchmarks,
        today,
        computed_at,
    } = *input;
    let load_points = build_daily_load_points(wellness, activities);
    let load_series = compute_load_series(&load_points);
    let ctl_delta_28d = load_series
        .iter()
        .rfind(|m| m.date <= today)
        .and_then(|m| m.ctl_delta_28d);

    let running = derive_running_benchmarks(activities, ctl_delta_28d);
    let swimming = derive_swimming_benchmarks(None, activities);
    let vo2_points: Vec<(NaiveDate, f64)> = wellness
        .iter()
        .filter_map(|w| {
            let v = w.vo2_max?.running.or(w.vo2_max?.cycling)?;
            Some((w.date, v))
        })
        .collect();
    let hrv_values: Vec<f64> = wellness
        .iter()
        .filter_map(|w| w.hrv.as_ref()?.last_night_avg_ms)
        .collect();
    let health = derive_general_health_benchmarks(&vo2_points, &hrv_values, activities, today);

    let mut benchmarks = Vec::new();
    if let Some(run) = &running {
        for (label, key) in [
            ("5K", MetricKey::Pred5kSec),
            ("Half Marathon", MetricKey::PredHmSec),
            ("Marathon", MetricKey::PredMarathonSec),
        ] {
            if let Some(pred) = run.predictions.iter().find(|p| p.distance_label == label) {
                benchmarks.push(PlanBenchmarkItemDto {
                    label: format!("{label} Projection"),
                    // ALLOW: race prediction seconds fit cleanly in f64.
                    #[allow(clippy::cast_precision_loss)]
                    value: pred.projected_time_sec as f64,
                    unit: "sec".to_owned(),
                    trend_30d: benchmark_trend_30d(latest_benchmarks, key),
                });
            }
        }
    }
    if let Some(ftp) = latest_benchmarks
        .iter()
        .find(|b| b.metric_key == MetricKey::FtpW)
    {
        benchmarks.push(PlanBenchmarkItemDto {
            label: "Estimated FTP".to_owned(),
            value: round_1dp(ftp.value),
            unit: "W".to_owned(),
            trend_30d: benchmark_trend_30d(latest_benchmarks, MetricKey::FtpW),
        });
    }
    if let Some(css) = swimming.critical_swim_speed_sec_per_100m {
        benchmarks.push(PlanBenchmarkItemDto {
            label: "Critical Swim Speed".to_owned(),
            value: round_1dp(css),
            unit: "sec/100m".to_owned(),
            trend_30d: benchmark_trend_30d(latest_benchmarks, MetricKey::CssSecPer100m),
        });
    }
    benchmarks.push(PlanBenchmarkItemDto {
        label: "Weekly Zone 2".to_owned(),
        value: round_1dp(health.zone2_weekly_minutes),
        unit: "min".to_owned(),
        trend_30d: benchmark_trend_30d(latest_benchmarks, MetricKey::Zone2WeeklyMin),
    });

    let (current_projection, delta_to_goal, on_track) = compute_goal_alignment(
        plan.goal_metric.as_ref(),
        running.as_ref(),
        &swimming,
        latest_benchmarks,
    );

    PlanBenchmarksResponse {
        plan_id: plan.id.as_str().to_owned(),
        kind: enum_to_wire(&plan.kind),
        computed_at,
        goal_metric: plan.goal_metric.as_ref().map(GoalMetricDto::from),
        current_projection: current_projection.map(round_1dp),
        delta_to_goal: delta_to_goal.map(round_1dp),
        on_track,
        benchmarks,
    }
}

fn compute_goal_alignment(
    goal: Option<&GoalMetric>,
    running: Option<&switchback_engine::RunningBenchmarks>,
    swimming: &switchback_engine::SwimmingBenchmarks,
    latest_benchmarks: &[Benchmark],
) -> (Option<f64>, Option<f64>, Option<bool>) {
    let Some(goal) = goal else {
        return (None, None, None);
    };
    let (projection, lower_is_better) = match goal.metric_type.as_str() {
        "race_time_sec" => {
            let label = goal.distance_label.as_deref().unwrap_or("Half Marathon");
            let proj = running
                .and_then(|r| {
                    r.predictions
                        .iter()
                        .find(|p| p.distance_label.eq_ignore_ascii_case(label))
                })
                .map(|p| {
                    // ALLOW: race prediction seconds fit cleanly in f64.
                    #[allow(clippy::cast_precision_loss)]
                    let v = p.projected_time_sec as f64;
                    v
                });
            (proj, true)
        }
        "ftp_watts" | "ftp_w" => (
            latest_benchmarks
                .iter()
                .filter(|b| b.metric_key == MetricKey::FtpW)
                .max_by_key(|b| b.recorded_date)
                .map(|b| b.value),
            false,
        ),
        "w_per_kg" => (
            latest_benchmarks
                .iter()
                .filter(|b| b.metric_key == MetricKey::WPerKg)
                .max_by_key(|b| b.recorded_date)
                .map(|b| b.value),
            false,
        ),
        "css_sec_per_100m" => (swimming.critical_swim_speed_sec_per_100m, true),
        _ => (None, false),
    };

    match projection {
        Some(proj) if proj.is_finite() => {
            let delta = proj - goal.target_value;
            let on_track = if lower_is_better {
                proj <= goal.target_value
            } else {
                proj >= goal.target_value
            };
            (Some(proj), Some(delta), Some(on_track))
        }
        _ => (None, None, None),
    }
}

fn benchmark_trend_30d(benchmarks: &[Benchmark], key: MetricKey) -> Option<f64> {
    let mut matching: Vec<&Benchmark> = benchmarks
        .iter()
        .filter(|b| b.metric_key == key && b.value.is_finite())
        .collect();
    if matching.len() < 2 {
        return None;
    }
    matching.sort_by_key(|b| b.recorded_date);
    let first = matching.first()?;
    let last = matching.last()?;
    Some(round_1dp(last.value - first.value))
}

/// Validates allowlisted proposal diff batch bounds (`<= 50`).
///
/// # Errors
/// Returns [`PlansError::Validation`] if `diffs.len() > MAX_PROPOSAL_DIFFS`.
pub fn validate_proposal_diffs(diffs: &[ProposalDiff]) -> Result<(), PlansError> {
    if diffs.len() > MAX_PROPOSAL_DIFFS {
        return Err(PlansError::Validation {
            field: "diffs".to_owned(),
            code: "too_many_diffs".to_owned(),
            message: format!(
                "proposal cannot contain more than {MAX_PROPOSAL_DIFFS} diff operations"
            ),
        });
    }
    Ok(())
}

/// Applies a single [`ProposalDiff`] to an existing [`PlannedWorkout`] in place.
///
/// # Errors
/// Returns [`PlansError::Validation`] or [`PlansError::Conflict`] on malformed `after` JSON or mismatched plan.
pub fn apply_diff_to_workout(
    workout: &mut PlannedWorkout,
    diff: &ProposalDiff,
    proposal_id: &ProposalId,
    now: DateTime<Utc>,
) -> Result<(), PlansError> {
    if workout.plan_id != diff.plan_id {
        return Err(PlansError::Conflict(
            "proposal diff target session does not belong to target plan".to_owned(),
        ));
    }
    let after = parse_after_json(diff)?;
    match diff.operation {
        ProposalDiffOp::ModifySession | ProposalDiffOp::MoveSession => {
            apply_workout_fields(workout, &after)?;
            workout.status = after
                .get("status")
                .and_then(Value::as_str)
                .map(parse_workout_status)
                .transpose()?
                .unwrap_or(WorkoutStatus::Modified);
        }
        ProposalDiffOp::SkipSession => {
            workout.status = WorkoutStatus::Skipped;
        }
        ProposalDiffOp::ScaleLoad => {
            if let Some(scale) = after
                .get("scale_factor")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && (0.0..=2.0).contains(v))
            {
                workout.planned_tss = (workout.planned_tss * scale).max(0.0);
                // ALLOW: workout durations fit cleanly in f64.
                #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
                let scaled_sec = ((workout.planned_duration_sec as f64) * scale).round() as i64;
                workout.planned_duration_sec = scaled_sec.max(0);
                workout.status = WorkoutStatus::Modified;
            } else {
                apply_workout_fields(workout, &after)?;
                workout.status = WorkoutStatus::Modified;
            }
        }
        ProposalDiffOp::AddSession => {
            return Err(PlansError::Validation {
                field: "diffs".to_owned(),
                code: "invalid_operation".to_owned(),
                message: "add_session cannot mutate an existing workout directly".to_owned(),
            });
        }
    }
    workout.modified_by_proposal_id = Some(proposal_id.clone());
    workout.updated_at = now;
    Ok(())
}

/// Applies a `scale_load` [`ProposalDiff`] to a [`TrainingPlan`].
///
/// # Errors
/// Returns [`PlansError::Validation`] if `after` JSON has invalid numeric values.
pub fn apply_diff_to_plan(
    plan: &mut TrainingPlan,
    diff: &ProposalDiff,
    now: DateTime<Utc>,
) -> Result<(), PlansError> {
    if diff.operation != ProposalDiffOp::ScaleLoad {
        return Ok(());
    }
    let after = parse_after_json(diff)?;
    if let Some(new_load) = after.get("weekly_target_load").and_then(Value::as_f64) {
        plan.weekly_target_load = Some(validate_weekly_load(new_load)?);
    } else if let Some(scale) = after
        .get("scale_factor")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && (0.1..=2.0).contains(v))
        && let Some(existing) = plan.weekly_target_load
    {
        plan.weekly_target_load = Some((existing * scale).max(10.0));
    }
    plan.updated_at = now;
    Ok(())
}

/// Builds a new [`PlannedWorkout`] for an [`ProposalDiffOp::AddSession`] diff operation.
///
/// # Errors
/// Returns [`PlansError::Validation`] if required fields (`date`) are missing or invalid.
pub fn build_new_workout_from_diff(
    plan: &TrainingPlan,
    diff: &ProposalDiff,
    proposal_id: &ProposalId,
    now: DateTime<Utc>,
) -> Result<PlannedWorkout, PlansError> {
    let after = parse_after_json(diff)?;
    let date_raw =
        after
            .get("date")
            .and_then(Value::as_str)
            .ok_or_else(|| PlansError::Validation {
                field: "diffs.after.date".to_owned(),
                code: "required".to_owned(),
                message: "add_session diff requires after.date".to_owned(),
            })?;
    let date = parse_date_field("date", date_raw)?;
    let sport = match after.get("sport").and_then(Value::as_str) {
        Some(raw) => parse_sport_category(raw)?,
        None => plan.sports.first().copied().unwrap_or(SportCategory::Other),
    };
    let intensity = match after.get("intensity").and_then(Value::as_str) {
        Some(raw) => parse_workout_intensity(raw)?,
        None => WorkoutIntensity::Easy,
    };
    let planned_duration_sec = after
        .get("planned_duration_min")
        .and_then(Value::as_i64)
        .map_or(1_800, |m| m.max(0).saturating_mul(60));
    let planned_tss = after
        .get("planned_load")
        .or_else(|| after.get("planned_tss"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(25.0);
    let title = after
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Added Session")
        .to_owned();
    let description = after
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let id = diff.session_id.clone().unwrap_or_else(WorkoutId::generate);

    Ok(PlannedWorkout {
        id,
        plan_id: plan.id.clone(),
        plan_priority: plan.priority,
        date,
        sort_order: 10,
        title,
        description,
        sport_category: sport,
        workout_type: intensity_to_workout_type(intensity),
        intensity,
        status: WorkoutStatus::Scheduled,
        planned_duration_sec,
        planned_distance_m: None,
        planned_tss,
        matched_activity_id: None,
        actual_duration_sec: None,
        actual_tss: None,
        adherence_score: None,
        modified_by_proposal_id: Some(proposal_id.clone()),
        created_at: now,
        updated_at: now,
    })
}

fn parse_after_json(diff: &ProposalDiff) -> Result<Value, PlansError> {
    let Some(raw) = diff.after.as_deref() else {
        return Ok(Value::Object(serde_json::Map::new()));
    };
    serde_json::from_str::<Value>(raw).map_err(|_| PlansError::Validation {
        field: "diffs.after".to_owned(),
        code: "invalid_json".to_owned(),
        message: "proposal diff 'after' must be valid JSON".to_owned(),
    })
}

fn apply_workout_fields(workout: &mut PlannedWorkout, after: &Value) -> Result<(), PlansError> {
    if let Some(date_raw) = after.get("date").and_then(Value::as_str) {
        workout.date = parse_date_field("date", date_raw)?;
    }
    if let Some(title_raw) = after.get("title").and_then(Value::as_str) {
        workout.title = validate_bounded_text("title", title_raw, 1, 160, true)?;
    }
    if let Some(desc_raw) = after.get("description").and_then(Value::as_str) {
        workout.description = validate_bounded_text("description", desc_raw, 0, 2_000, false)?;
    }
    if let Some(intensity_raw) = after.get("intensity").and_then(Value::as_str) {
        workout.intensity = parse_workout_intensity(intensity_raw)?;
        workout.workout_type = intensity_to_workout_type(workout.intensity);
    }
    if let Some(mins) = after.get("planned_duration_min").and_then(Value::as_i64) {
        if !(0..=1_440).contains(&mins) {
            return Err(PlansError::Validation {
                field: "planned_duration_min".to_owned(),
                code: "range".to_owned(),
                message: "planned_duration_min must be between 0 and 1440".to_owned(),
            });
        }
        workout.planned_duration_sec = mins * 60;
    } else if let Some(secs) = after.get("planned_duration_sec").and_then(Value::as_i64) {
        workout.planned_duration_sec = secs.max(0);
    }
    if let Some(load) = after
        .get("planned_load")
        .or_else(|| after.get("planned_tss"))
        .and_then(Value::as_f64)
    {
        if !load.is_finite() || !(0.0..=1_000.0).contains(&load) {
            return Err(PlansError::Validation {
                field: "planned_load".to_owned(),
                code: "range".to_owned(),
                message: "planned_load must be between 0 and 1000".to_owned(),
            });
        }
        workout.planned_tss = load;
    }
    Ok(())
}

/// Maps a [`WorkoutIntensity`] to a default [`WorkoutType`].
#[must_use]
pub const fn intensity_to_workout_type(intensity: WorkoutIntensity) -> WorkoutType {
    match intensity {
        WorkoutIntensity::Recovery => WorkoutType::Recovery,
        WorkoutIntensity::Easy | WorkoutIntensity::Moderate => WorkoutType::Easy,
        WorkoutIntensity::Tempo => WorkoutType::Tempo,
        WorkoutIntensity::Threshold => WorkoutType::Threshold,
        WorkoutIntensity::Vo2Max => WorkoutType::Vo2max,
        WorkoutIntensity::Strength => WorkoutType::Strength,
    }
}

fn build_daily_load_points(
    wellness: &[DailyWellness],
    activities: &[Activity],
) -> Vec<DailyLoadPoint> {
    let mut totals: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    for act in activities {
        if let Some(tss) = act.training_load.filter(|v| v.is_finite() && *v > 0.0) {
            *totals.entry(act.local_date).or_insert(0.0) += tss;
        }
    }
    for w in wellness {
        if w.total_daily_tss.is_finite() && w.total_daily_tss > 0.0 {
            let entry = totals.entry(w.date).or_insert(0.0);
            *entry = (*entry).max(w.total_daily_tss);
        }
    }
    totals
        .into_iter()
        .map(|(date, tss)| DailyLoadPoint { date, tss })
        .collect()
}

fn round_i64(value: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    // ALLOW: readiness score is clamped to 0..=100.
    #[allow(clippy::cast_possible_truncation)]
    let rounded = value.round() as i64;
    rounded
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use switchback_domain::{HrvStatus, HrvSummary, PlanId, PlanPhase, SleepSummary};

    #[test]
    fn test_validate_plan_kind_and_dates_enforces_cross_field_rules() {
        let start = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let target = NaiveDate::from_ymd_opt(2027, 4, 18).unwrap();
        let before = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();

        assert!(validate_plan_kind_and_dates(PlanKind::DateBound, start, Some(target)).is_ok());
        assert!(validate_plan_kind_and_dates(PlanKind::DateBound, start, Some(start)).is_ok());
        assert!(validate_plan_kind_and_dates(PlanKind::DateBound, start, None).is_err());
        assert!(validate_plan_kind_and_dates(PlanKind::DateBound, start, Some(before)).is_err());

        assert!(validate_plan_kind_and_dates(PlanKind::Ongoing, start, None).is_ok());
        assert!(validate_plan_kind_and_dates(PlanKind::Ongoing, start, Some(target)).is_err());
    }

    fn build_conflict_plans_and_workouts(
        now: DateTime<Utc>,
        date: NaiveDate,
    ) -> (Vec<TrainingPlan>, Vec<PlannedWorkout>) {
        let p_primary = TrainingPlan {
            id: PlanId::new("plan-primary").unwrap(),
            title: "HM Sub-1:45".to_owned(),
            description: String::new(),
            kind: PlanKind::DateBound,
            priority: PlanPriority::Primary,
            status: PlanStatus::Active,
            sports: vec![SportCategory::Running],
            start_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            target_date: Some(NaiveDate::from_ymd_opt(2027, 4, 18).unwrap()),
            goal_metric: None,
            weekly_target_hours: Some(6.0),
            weekly_target_load: Some(280.0),
            current_phase: PlanPhase::Build,
            progress_pct: 20.0,
            created_at: now,
            updated_at: now,
        };
        let p_support = TrainingPlan {
            id: PlanId::new("plan-support").unwrap(),
            title: "Strength".to_owned(),
            priority: PlanPriority::Supporting,
            kind: PlanKind::Ongoing,
            target_date: None,
            sports: vec![SportCategory::Strength],
            weekly_target_load: Some(140.0),
            ..p_primary.clone()
        };
        let workouts = vec![
            PlannedWorkout {
                id: WorkoutId::new("sess-1").unwrap(),
                plan_id: p_primary.id.clone(),
                plan_priority: PlanPriority::Primary,
                date,
                sort_order: 0,
                title: "Threshold 3x10m".to_owned(),
                description: String::new(),
                sport_category: SportCategory::Running,
                workout_type: WorkoutType::Threshold,
                intensity: WorkoutIntensity::Threshold,
                status: WorkoutStatus::Scheduled,
                planned_duration_sec: 3_300,
                planned_distance_m: None,
                planned_tss: 62.0,
                matched_activity_id: None,
                actual_duration_sec: None,
                actual_tss: None,
                adherence_score: None,
                modified_by_proposal_id: None,
                created_at: now,
                updated_at: now,
            },
            PlannedWorkout {
                id: WorkoutId::new("sess-2").unwrap(),
                plan_id: p_support.id.clone(),
                plan_priority: PlanPriority::Supporting,
                date,
                sort_order: 1,
                title: "Heavy Lower Strength".to_owned(),
                description: String::new(),
                sport_category: SportCategory::Strength,
                workout_type: WorkoutType::Strength,
                intensity: WorkoutIntensity::Strength,
                status: WorkoutStatus::Scheduled,
                planned_duration_sec: 3_000,
                planned_distance_m: None,
                planned_tss: 48.0,
                matched_activity_id: None,
                actual_duration_sec: None,
                actual_tss: None,
                adherence_score: None,
                modified_by_proposal_id: None,
                created_at: now,
                updated_at: now,
            },
        ];
        (vec![p_primary, p_support], workouts)
    }

    fn build_strained_wellness(now: DateTime<Utc>, date: NaiveDate) -> Vec<DailyWellness> {
        // Suppressed HRV + short sleep puts readiness into Caution/Overreaching.
        let mut wellness: Vec<DailyWellness> = (1..=20)
            .map(|offset| DailyWellness {
                date: date - Duration::days(offset),
                hrv: Some(HrvSummary {
                    last_night_avg_ms: Some(62.0),
                    status: HrvStatus::Balanced,
                    ..HrvSummary::default()
                }),
                rhr_bpm: Some(49),
                sleep: Some(SleepSummary {
                    duration_sec: Some(28_800),
                    score: Some(85),
                    ..SleepSummary::default()
                }),
                body_battery: None,
                stress: None,
                spo2: None,
                weight_kg: None,
                steps: None,
                hydration_ml: None,
                active_kcal: None,
                vo2_max: None,
                fitness_age: None,
                total_daily_tss: 55.0,
                readiness: None,
                sources: vec![],
                created_at: now,
                updated_at: now,
            })
            .collect();
        wellness.push(DailyWellness {
            date,
            hrv: Some(HrvSummary {
                last_night_avg_ms: Some(45.0),
                status: HrvStatus::Low,
                ..HrvSummary::default()
            }),
            rhr_bpm: Some(56),
            sleep: Some(SleepSummary {
                duration_sec: Some(18_000),
                score: Some(54),
                ..SleepSummary::default()
            }),
            ..wellness[0].clone()
        });
        wellness
    }

    #[test]
    fn test_unified_schedule_flags_conflict_and_recommends_supporting_trim() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 6, 0, 0).unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let (plans, workouts) = build_conflict_plans_and_workouts(now, date);
        let wellness = build_strained_wellness(now, date);

        let sched = build_unified_schedule(&ScheduleBuildInput {
            start_date: date,
            end_date: date,
            active_plans: &plans,
            workouts: &workouts,
            wellness: &wellness,
            activities: &[],
            active_life_events: &[],
        });

        assert_eq!(sched.days.len(), 1);
        let day = &sched.days[0];
        assert!(day.has_conflict);
        assert!(day.daily_budget_load < 60.0);
        let reason = day.conflict_reason.as_deref().unwrap();
        assert!(reason.contains("Primary and Supporting"));
        assert!(reason.contains("Supporting plan"));
        assert_eq!(day.sessions[0].core.plan_priority, "primary");
        assert_eq!(day.sessions[1].core.plan_priority, "supporting");

        let zero_from_neg = round_1dp(-0.01);
        assert_eq!(zero_from_neg.to_bits(), 0.0_f64.to_bits());
        assert!(!zero_from_neg.is_sign_negative());
        assert!(!round_1dp(-0.0).is_sign_negative());
    }
}

#[cfg(test)]
#[path = "logic_test.rs"]
mod extra_tests;
