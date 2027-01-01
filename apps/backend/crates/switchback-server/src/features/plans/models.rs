//! Wire DTOs (`snake_case`) for the `plans` vertical slice matching `api_contracts.md` §8.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use switchback_domain::{GoalMetric, PlannedWorkout, TrainingPlan};
use utoipa::ToSchema;
use validator::Validate;

/// Deserializes an omitted field as `None`, explicit `null` as `Some(None)`, and value as `Some(Some(v))`.
#[allow(clippy::option_option)] // ALLOW: Required to distinguish PATCH omission vs explicit null clear.
fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Query parameters for `GET /api/v1/plans`.
#[derive(Debug, Default, Clone, Deserialize, ToSchema)]
pub struct ListPlansQuery {
    /// Optional status filter (`active`, `paused`, `completed`, `archived`).
    pub status: Option<String>,
    /// Optional kind filter (`date_bound`, `ongoing`).
    pub kind: Option<String>,
}

/// Query parameters for `GET /api/v1/plans/schedule`.
#[derive(Debug, Default, Clone, Deserialize, ToSchema)]
pub struct ScheduleQuery {
    /// Optional start date (`YYYY-MM-DD`); defaults to Monday of current week.
    pub start_date: Option<String>,
    /// Optional end date (`YYYY-MM-DD`); defaults to Sunday of current week.
    pub end_date: Option<String>,
}

/// Quantifiable plan goal metric wire DTO.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct GoalMetricDto {
    /// Metric discriminator (e.g., `"race_time_sec"`, `"ftp_watts"`).
    pub metric_type: String,
    /// Optional race distance label (e.g., `"Half Marathon"`).
    pub distance_label: Option<String>,
    /// Target numeric value.
    pub target_value: f64,
    /// Unit string (e.g., `"sec"`, `"W"`).
    pub unit: String,
}

impl From<&GoalMetric> for GoalMetricDto {
    fn from(m: &GoalMetric) -> Self {
        Self {
            metric_type: m.metric_type.clone(),
            distance_label: m.distance_label.clone(),
            target_value: m.target_value,
            unit: m.unit.clone(),
        }
    }
}

impl From<GoalMetricDto> for GoalMetric {
    fn from(dto: GoalMetricDto) -> Self {
        Self {
            metric_type: dto.metric_type,
            distance_label: dto.distance_label,
            target_value: dto.target_value,
            unit: dto.unit,
        }
    }
}

/// Summary view of a training plan returned by `GET /api/v1/plans`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlanSummaryDto {
    /// Plan identifier.
    pub plan_id: String,
    /// Plan title.
    pub title: String,
    /// Plan kind (`"date_bound"` or `"ongoing"`).
    pub kind: String,
    /// Plan priority (`"primary"` or `"supporting"`).
    pub priority: String,
    /// Lifecycle status (`"active"`, `"paused"`, `"completed"`, `"archived"`).
    pub status: String,
    /// Covered sport categories.
    pub sports: Vec<String>,
    /// Plan start date (`YYYY-MM-DD`).
    pub start_date: NaiveDate,
    /// Target completion date (`null` for `ongoing`).
    pub target_date: Option<NaiveDate>,
    /// Optional goal metric target.
    pub goal_metric: Option<GoalMetricDto>,
    /// Target weekly hours.
    pub weekly_target_hours: Option<f64>,
    /// Target weekly load (`TSS`).
    pub weekly_target_load: Option<f64>,
    /// Progress percentage (`0.0..=100.0`).
    pub progress_pct: f64,
    /// Historical session adherence percentage (`0.0..=100.0`).
    pub adherence_pct: f64,
    /// Periodization phase display label.
    pub current_phase: String,
    /// Freeform plan notes.
    pub notes: String,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Wrapper returned by `GET /api/v1/plans`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlanListResponse {
    /// Matching training plans.
    pub items: Vec<PlanSummaryDto>,
}

/// Planned workout session wire DTO.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlannedSessionResponse {
    /// Session identifier.
    pub session_id: String,
    /// Owning plan identifier.
    pub plan_id: String,
    /// Owning plan priority (`"primary"` or `"supporting"`).
    pub plan_priority: String,
    /// Scheduled local date (`YYYY-MM-DD`).
    pub date: NaiveDate,
    /// Sport category.
    pub sport: String,
    /// Session title.
    pub title: String,
    /// Session intensity classification.
    pub intensity: String,
    /// Prescribed duration in minutes.
    pub planned_duration_min: i64,
    /// Prescribed training load (`TSS`).
    pub planned_load: f64,
    /// Execution status (`"scheduled"`, `"completed"`, `"skipped"`, `"modified"`, `"rest"`).
    pub status: String,
    /// Session prescription details.
    pub description: String,
    /// Matched completed activity identifier, if linked.
    pub matched_activity_id: Option<String>,
}

impl From<&PlannedWorkout> for PlannedSessionResponse {
    fn from(w: &PlannedWorkout) -> Self {
        Self {
            session_id: w.id.as_str().to_owned(),
            plan_id: w.plan_id.as_str().to_owned(),
            plan_priority: enum_to_wire(&w.plan_priority),
            date: w.date,
            sport: enum_to_wire(&w.sport_category),
            title: w.title.clone(),
            intensity: enum_to_wire(&w.intensity),
            planned_duration_min: (w.planned_duration_sec.max(0) + 30) / 60,
            planned_load: round_1dp(w.planned_tss),
            status: normalize_workout_status_wire(w.status),
            description: w.description.clone(),
            matched_activity_id: w
                .matched_activity_id
                .as_ref()
                .map(|id| id.as_str().to_owned()),
        }
    }
}

/// Full training plan detail including scheduled sessions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlanDetailResponse {
    /// Plan identifier.
    pub plan_id: String,
    /// Plan title.
    pub title: String,
    /// Plan kind (`"date_bound"` or `"ongoing"`).
    pub kind: String,
    /// Plan priority (`"primary"` or `"supporting"`).
    pub priority: String,
    /// Lifecycle status.
    pub status: String,
    /// Covered sport categories.
    pub sports: Vec<String>,
    /// Start date (`YYYY-MM-DD`).
    pub start_date: NaiveDate,
    /// Target completion date (`null` for `ongoing`).
    pub target_date: Option<NaiveDate>,
    /// Optional quantifiable goal metric.
    pub goal_metric: Option<GoalMetricDto>,
    /// Target weekly hours.
    pub weekly_target_hours: Option<f64>,
    /// Target weekly training load (`TSS`).
    pub weekly_target_load: Option<f64>,
    /// Progress percentage (`0.0..=100.0`).
    pub progress_pct: f64,
    /// Historical adherence percentage (`0.0..=100.0`).
    pub adherence_pct: f64,
    /// Periodization phase label.
    pub current_phase: String,
    /// Plan notes.
    pub notes: String,
    /// Sessions ordered chronologically.
    pub sessions: Vec<PlannedSessionResponse>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Schedule session entry enriched with parent `plan_title`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ScheduleSessionDto {
    /// Session identifier.
    pub session_id: String,
    /// Owning plan identifier.
    pub plan_id: String,
    /// Owning plan title.
    pub plan_title: String,
    /// Owning plan priority (`"primary"` or `"supporting"`).
    pub plan_priority: String,
    /// Sport category.
    pub sport: String,
    /// Session title.
    pub title: String,
    /// Session intensity.
    pub intensity: String,
    /// Prescribed duration in minutes.
    pub planned_duration_min: i64,
    /// Prescribed training load (`TSS`).
    pub planned_load: f64,
    /// Execution status.
    pub status: String,
    /// Prescription description.
    pub description: String,
    /// Matched completed activity ID, if any.
    pub matched_activity_id: Option<String>,
}

/// Lightweight completed activity embedded inside a schedule day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ScheduleCompletedActivityDto {
    /// Activity identifier.
    pub activity_id: String,
    /// Display name.
    pub name: String,
    /// Sport category.
    pub sport: String,
    /// Duration in minutes.
    pub duration_min: i64,
    /// Distance in meters.
    pub distance_m: Option<f64>,
    /// Completed training load (`TSS`).
    pub training_load: Option<f64>,
    /// Matched session ID, if linked.
    pub matched_session_id: Option<String>,
}

/// Single day inside the unified multi-plan schedule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ScheduleDayDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub date: NaiveDate,
    /// Daily readiness score (`0..=100`).
    pub readiness_score: i64,
    /// Fatigue-adjusted daily load budget (`TSS`).
    pub daily_budget_load: f64,
    /// Total planned active session load (`TSS`).
    pub planned_load: f64,
    /// Total completed activity load (`TSS`).
    pub completed_load: f64,
    /// `true` when cross-plan hard sessions stack under caution/overreaching readiness.
    pub has_conflict: bool,
    /// Human-readable conflict description and scaling guidance.
    pub conflict_reason: Option<String>,
    /// Scheduled sessions across active plans ordered by priority then `sort_order`.
    pub sessions: Vec<ScheduleSessionDto>,
    /// Completed activities logged on this date.
    pub completed_activities: Vec<ScheduleCompletedActivityDto>,
}

/// Response returned by `GET /api/v1/plans/schedule`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlansScheduleResponse {
    /// Inclusive window start (`YYYY-MM-DD`).
    pub start_date: NaiveDate,
    /// Inclusive window end (`YYYY-MM-DD`).
    pub end_date: NaiveDate,
    /// Sum of daily fatigue-adjusted budgets across the window.
    pub weekly_budget_load: f64,
    /// Sum of planned load across the window.
    pub weekly_planned_load: f64,
    /// Sum of completed activity load across the window.
    pub weekly_completed_load: f64,
    /// Daily schedule entries in ascending chronological order.
    pub days: Vec<ScheduleDayDto>,
}

/// Request payload for `POST /api/v1/plans`.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct CreatePlanRequest {
    /// Plan title (`1..=120` chars).
    pub title: String,
    /// Plan kind (`"date_bound"` or `"ongoing"`).
    pub kind: String,
    /// Adaptation priority (`"primary"` or `"supporting"`).
    pub priority: String,
    /// Non-empty list of sport categories.
    pub sports: Vec<String>,
    /// Start date (`YYYY-MM-DD`).
    pub start_date: String,
    /// Required for `date_bound` (`>= start_date`); MUST be `null`/omitted for `ongoing`.
    pub target_date: Option<String>,
    /// Optional quantifiable goal metric.
    pub goal_metric: Option<GoalMetricDto>,
    /// Optional weekly duration target in hours.
    pub weekly_target_hours: Option<f64>,
    /// Optional weekly training load target (`TSS`).
    pub weekly_target_load: Option<f64>,
    /// Optional freeform plan notes.
    #[serde(default)]
    pub notes: Option<String>,
    /// When `true`, invokes `PlanGeneratorPort` to seed initial workouts.
    #[serde(default)]
    pub generate_with_ai: bool,
}

/// Partial update request for `PATCH /api/v1/plans/{plan_id}`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct UpdatePlanRequest {
    /// Optional updated title.
    pub title: Option<String>,
    /// Optional updated kind (`"date_bound"` or `"ongoing"`).
    pub kind: Option<String>,
    /// Optional updated priority (`"primary"` or `"supporting"`).
    pub priority: Option<String>,
    /// Optional updated status.
    pub status: Option<String>,
    /// Optional updated start date (`YYYY-MM-DD`).
    pub start_date: Option<String>,
    /// Optional updated target date; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub target_date: Option<Option<String>>,
    /// Optional updated goal metric; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub goal_metric: Option<Option<GoalMetricDto>>,
    /// Optional updated weekly hours; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub weekly_target_hours: Option<Option<f64>>,
    /// Optional updated weekly load; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub weekly_target_load: Option<Option<f64>>,
    /// Optional updated notes.
    pub notes: Option<String>,
}

/// Request payload for `PUT /api/v1/plans/{plan_id}/priority`.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct UpdatePlanPriorityRequest {
    /// Target priority (`"primary"` or `"supporting"`).
    pub priority: String,
}

/// Partial update request for `PATCH /api/v1/plans/{plan_id}/sessions/{session_id}`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct UpdateSessionRequest {
    /// Optional updated local date (`YYYY-MM-DD`).
    pub date: Option<String>,
    /// Optional updated title (`1..=160` chars).
    pub title: Option<String>,
    /// Optional updated intensity.
    pub intensity: Option<String>,
    /// Optional updated planned duration in minutes.
    pub planned_duration_min: Option<i64>,
    /// Optional updated planned load (`TSS`).
    pub planned_load: Option<f64>,
    /// Optional updated execution status.
    pub status: Option<String>,
    /// Optional updated description.
    pub description: Option<String>,
}

/// Single benchmark row returned by `GET /api/v1/plans/{plan_id}/benchmarks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlanBenchmarkItemDto {
    /// Human-readable benchmark label.
    pub label: String,
    /// Current deterministic value.
    pub value: f64,
    /// Display unit.
    pub unit: String,
    /// 30-day trend delta when historical snapshots exist.
    pub trend_30d: Option<f64>,
}

/// Response returned by `GET /api/v1/plans/{plan_id}/benchmarks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PlanBenchmarksResponse {
    /// Plan identifier.
    pub plan_id: String,
    /// Plan kind (`"date_bound"` or `"ongoing"`).
    pub kind: String,
    /// Computation timestamp (UTC).
    pub computed_at: DateTime<Utc>,
    /// Optional configured goal metric.
    pub goal_metric: Option<GoalMetricDto>,
    /// Deterministic projection matching `goal_metric`, if computable.
    pub current_projection: Option<f64>,
    /// Signed delta (`current_projection - target_value`).
    pub delta_to_goal: Option<f64>,
    /// Whether the athlete is currently projected to hit `goal_metric`.
    pub on_track: Option<bool>,
    /// Relevant sport and aerobic benchmarks.
    pub benchmarks: Vec<PlanBenchmarkItemDto>,
}

/// Builds a [`PlanSummaryDto`] from a domain [`TrainingPlan`] and computed progress/adherence.
#[must_use]
pub fn plan_to_summary(
    plan: &TrainingPlan,
    progress_pct: f64,
    adherence_pct: f64,
) -> PlanSummaryDto {
    PlanSummaryDto {
        plan_id: plan.id.as_str().to_owned(),
        title: plan.title.clone(),
        kind: enum_to_wire(&plan.kind),
        priority: enum_to_wire(&plan.priority),
        status: enum_to_wire(&plan.status),
        sports: plan.sports.iter().map(|s| s.as_str().to_owned()).collect(),
        start_date: plan.start_date,
        target_date: plan.target_date,
        goal_metric: plan.goal_metric.as_ref().map(GoalMetricDto::from),
        weekly_target_hours: plan.weekly_target_hours,
        weekly_target_load: plan.weekly_target_load,
        progress_pct: round_1dp(progress_pct),
        adherence_pct: round_1dp(adherence_pct),
        current_phase: enum_to_wire(&plan.current_phase),
        notes: plan.description.clone(),
        created_at: plan.created_at,
        updated_at: plan.updated_at,
    }
}

/// Builds a [`PlanDetailResponse`] from a domain [`TrainingPlan`] and its workouts.
#[must_use]
pub fn plan_to_detail(
    plan: &TrainingPlan,
    workouts: &[PlannedWorkout],
    progress_pct: f64,
    adherence_pct: f64,
) -> PlanDetailResponse {
    PlanDetailResponse {
        plan_id: plan.id.as_str().to_owned(),
        title: plan.title.clone(),
        kind: enum_to_wire(&plan.kind),
        priority: enum_to_wire(&plan.priority),
        status: enum_to_wire(&plan.status),
        sports: plan.sports.iter().map(|s| s.as_str().to_owned()).collect(),
        start_date: plan.start_date,
        target_date: plan.target_date,
        goal_metric: plan.goal_metric.as_ref().map(GoalMetricDto::from),
        weekly_target_hours: plan.weekly_target_hours,
        weekly_target_load: plan.weekly_target_load,
        progress_pct: round_1dp(progress_pct),
        adherence_pct: round_1dp(adherence_pct),
        current_phase: enum_to_wire(&plan.current_phase),
        notes: plan.description.clone(),
        sessions: workouts.iter().map(PlannedSessionResponse::from).collect(),
        created_at: plan.created_at,
        updated_at: plan.updated_at,
    }
}

/// Normalizes DB `"planned"` status to API wire `"scheduled"`.
#[must_use]
pub fn normalize_workout_status_wire(status: switchback_domain::WorkoutStatus) -> String {
    match status {
        switchback_domain::WorkoutStatus::Planned | switchback_domain::WorkoutStatus::Scheduled => {
            "scheduled".to_owned()
        }
        other => enum_to_wire(&other),
    }
}

/// Helper converting a serde enum to its lowercase `snake_case` wire string.
#[must_use]
pub fn enum_to_wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Rounds finite floats to 1 decimal place and normalizes `-0.0` to `0.0`.
#[must_use]
pub fn round_1dp(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value * 10.0).round() / 10.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}
