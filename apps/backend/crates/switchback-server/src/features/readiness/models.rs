//! Wire DTOs (`snake_case`) for the `readiness` vertical slice matching `api_contracts.md` §7.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use switchback_domain::LifeEvent;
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

/// Query parameters for `GET /api/v1/readiness/overview`.
#[derive(Debug, Default, Clone, Deserialize, ToSchema)]
pub struct OverviewQuery {
    /// Optional target calendar date (`YYYY-MM-DD`); defaults to today in user TZ.
    pub date: Option<String>,
}

/// Query parameters for `GET /api/v1/readiness/trends`.
#[derive(Debug, Default, Clone, Deserialize, ToSchema)]
pub struct TrendsQuery {
    /// Number of trailing calendar days (`7..=365`, default `30`).
    pub days: Option<i64>,
}

/// Query parameters for `GET /api/v1/readiness/life-events`.
#[derive(Debug, Default, Clone, Deserialize, ToSchema)]
pub struct ListLifeEventsQuery {
    /// Optional inclusive window start (`YYYY-MM-DD`).
    pub start_date: Option<String>,
    /// Optional inclusive window end (`YYYY-MM-DD`).
    pub end_date: Option<String>,
    /// When `true`, filters to active events only.
    pub active_only: Option<bool>,
}

/// Banister load metrics snapshot nested inside [`ReadinessOverviewResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TrainingLoadSummaryDto {
    /// Chronic training load (42-day EWMA).
    pub ctl: f64,
    /// Acute training load (7-day EWMA).
    pub atl: f64,
    /// Training stress balance (`CTL - ATL`).
    pub tsb: f64,
    /// Acute-to-chronic workload ratio (`null` with < 28 days of data).
    pub acwr: Option<f64>,
    /// ACWR risk classification (`undertraining`, `optimal`, `elevated`, `high_risk`).
    pub acwr_zone: Option<String>,
}

/// Physiological signal readings and baseline deltas nested inside [`ReadinessOverviewResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReadinessSignalsDto {
    /// Overnight HRV reading (ms).
    pub hrv_ms: Option<f64>,
    /// 7-day rolling HRV baseline (ms).
    pub hrv_baseline_7d_ms: Option<f64>,
    /// 30-day rolling HRV baseline (ms).
    pub hrv_baseline_30d_ms: Option<f64>,
    /// Percentage delta vs 30-day HRV baseline.
    pub hrv_delta_pct: Option<f64>,
    /// Resting heart rate (bpm).
    pub resting_hr_bpm: Option<i64>,
    /// 30-day resting HR baseline (bpm).
    pub resting_hr_baseline_30d: Option<f64>,
    /// Resting HR delta vs 30-day baseline (bpm).
    pub resting_hr_delta_bpm: Option<f64>,
    /// Last night's sleep duration (minutes).
    pub sleep_duration_min: Option<i64>,
    /// Cumulative 7-day sleep debt (hours).
    pub sleep_debt_hours_7d: Option<f64>,
    /// Morning Body Battery recharge level (`0..=100`).
    pub body_battery_morning: Option<i64>,
    /// Daily average stress score (`0..=100`).
    pub stress_avg: Option<i64>,
}

/// Triage summary nested inside [`ReadinessOverviewResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReadinessTriageDto {
    /// Intelligence layer (`deterministic`, `jev`, `llm_fallback`, `mock`).
    pub decision_layer: String,
    /// Normalized overtraining risk (`0.0..=1.0`).
    pub overtraining_risk: f64,
    /// Normalized missed key session risk (`0.0..=1.0`).
    pub missed_key_session: f64,
    /// Normalized schedule conflict risk (`0.0..=1.0`).
    pub schedule_conflict: f64,
    /// Recommended action (`keep_plan`, `downgrade_today`, `swap_rest`, `restructure_week`).
    pub recommended_action: String,
    /// Decision confidence (`0.0..=1.0`).
    pub confidence: f64,
    /// Estimated readiness fit for prescribed intensity (`0.0..=5.0`).
    pub session_readiness_fit: f64,
}

/// Active life event summary embedded in [`ReadinessOverviewResponse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ActiveLifeEventSummaryDto {
    /// Life event identifier.
    pub event_id: String,
    /// Event category.
    pub kind: String,
    /// Short event title.
    pub title: String,
    /// Inclusive start date (`YYYY-MM-DD`).
    pub start_date: NaiveDate,
    /// Inclusive end date (`YYYY-MM-DD`).
    pub end_date: NaiveDate,
    /// Severity level (`low`, `moderate`, `high`).
    pub severity: String,
}

impl From<&LifeEvent> for ActiveLifeEventSummaryDto {
    fn from(event: &LifeEvent) -> Self {
        Self {
            event_id: event.id.as_str().to_owned(),
            kind: enum_to_wire(&event.kind),
            title: event.title.clone(),
            start_date: event.start_date,
            end_date: event.end_date,
            severity: enum_to_wire(&event.severity),
        }
    }
}

/// Factor contributing to the composite readiness score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ReadinessFactorDto {
    /// Machine-readable factor code.
    pub code: String,
    /// Rounded point impact (negative = fatigue deduction).
    pub impact: i64,
    /// Concise human-readable explanation.
    pub summary: String,
}

/// Response returned by `GET /api/v1/readiness/overview`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReadinessOverviewResponse {
    /// Evaluated calendar date (`YYYY-MM-DD`).
    pub date: NaiveDate,
    /// Composite readiness score (`0..=100`).
    pub score: i64,
    /// Readiness status (`balanced`, `caution`, `overreaching`, `insufficient_data`).
    pub status: String,
    /// Training load and ACWR summary.
    pub training_load: TrainingLoadSummaryDto,
    /// Underlying physiological signal readings and baselines.
    pub signals: ReadinessSignalsDto,
    /// Deterministic or escalated triage summary.
    pub triage: ReadinessTriageDto,
    /// Active life events overlapping `date`.
    pub active_life_events: Vec<ActiveLifeEventSummaryDto>,
    /// Factors explaining deductions or boosts.
    pub factors: Vec<ReadinessFactorDto>,
    /// Number of currently pending adaptive proposals.
    pub pending_proposal_count: i64,
    /// Computation timestamp (UTC).
    pub computed_at: DateTime<Utc>,
}

/// Single daily entry returned by `GET /api/v1/readiness/trends`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReadinessTrendPointDto {
    /// Calendar date (`YYYY-MM-DD`).
    pub date: NaiveDate,
    /// Readiness score (`0..=100`).
    pub readiness_score: i64,
    /// Readiness status string.
    pub status: String,
    /// Chronic training load (`CTL`).
    pub ctl: f64,
    /// Acute training load (`ATL`).
    pub atl: f64,
    /// Training stress balance (`TSB`).
    pub tsb: f64,
    /// Acute-to-chronic workload ratio (`ACWR`).
    pub acwr: Option<f64>,
    /// Total daily load (`TSS`).
    pub daily_load: f64,
    /// Overnight HRV (ms).
    pub hrv_ms: Option<f64>,
    /// 7-day rolling HRV baseline (ms).
    pub hrv_baseline_7d_ms: Option<f64>,
    /// 30-day rolling HRV baseline (ms).
    pub hrv_baseline_30d_ms: Option<f64>,
    /// Resting heart rate (bpm).
    pub resting_hr_bpm: Option<i64>,
    /// Sleep duration (minutes).
    pub sleep_duration_min: Option<i64>,
    /// Daily average stress (`0..=100`).
    pub stress_avg: Option<i64>,
}

/// Response returned by `GET /api/v1/readiness/trends`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReadinessTrendsResponse {
    /// Requested window length in days (`7..=365`).
    pub days: i64,
    /// First date in the returned series.
    pub start_date: NaiveDate,
    /// Final date in the returned series.
    pub end_date: NaiveDate,
    /// Daily readiness and load points in ascending date order.
    pub points: Vec<ReadinessTrendPointDto>,
}

/// Full life event response returned by life-event endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LifeEventResponse {
    /// Life event identifier.
    pub event_id: String,
    /// Event category.
    pub kind: String,
    /// Event title.
    pub title: String,
    /// Inclusive start date (`YYYY-MM-DD`).
    pub start_date: NaiveDate,
    /// Inclusive end date (`YYYY-MM-DD`).
    pub end_date: NaiveDate,
    /// Severity level (`low`, `moderate`, `high`).
    pub severity: String,
    /// Freeform context notes.
    pub notes: String,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

impl From<&LifeEvent> for LifeEventResponse {
    fn from(event: &LifeEvent) -> Self {
        Self {
            event_id: event.id.as_str().to_owned(),
            kind: enum_to_wire(&event.kind),
            title: event.title.clone(),
            start_date: event.start_date,
            end_date: event.end_date,
            severity: enum_to_wire(&event.severity),
            notes: event.notes.clone(),
            created_at: event.created_at,
            updated_at: event.updated_at,
        }
    }
}

/// Response wrapper for `GET /api/v1/readiness/life-events`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LifeEventListResponse {
    /// Matching life events.
    pub items: Vec<LifeEventResponse>,
}

/// Request payload for `POST /api/v1/readiness/life-events`.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct CreateLifeEventRequest {
    /// Event category (`travel`, `illness`, `injury`, `late_night`, `high_work_stress`, `poor_sleep`, `altitude`, `note`, `other`).
    pub kind: String,
    /// Short event title (`1..=120` chars).
    pub title: String,
    /// Inclusive start date (`YYYY-MM-DD`).
    pub start_date: String,
    /// Optional inclusive end date (`YYYY-MM-DD`; defaults to `start_date`).
    pub end_date: Option<String>,
    /// Recovery impact severity (`low`, `moderate`, `high`).
    pub severity: String,
    /// Optional context notes (`<= 2000` chars).
    #[serde(default)]
    pub notes: Option<String>,
    /// When `true`, invokes the triage port to optionally create a proposal.
    #[serde(default)]
    pub evaluate_proposals: bool,
}

/// Response returned by `POST /api/v1/readiness/life-events` (`201 Created`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CreateLifeEventResponse {
    /// Created life event record.
    pub event: LifeEventResponse,
    /// Readiness score evaluated for today (`0..=100`).
    pub readiness_score: i64,
    /// Proposal created in response to this life event, if any.
    pub proposal_id: Option<String>,
}

/// Partial update request for `PATCH /api/v1/readiness/life-events/{event_id}`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct UpdateLifeEventRequest {
    /// Optional updated category.
    pub kind: Option<String>,
    /// Optional updated title (`1..=120` chars).
    pub title: Option<String>,
    /// Optional updated start date (`YYYY-MM-DD`).
    pub start_date: Option<String>,
    /// Optional updated end date (`YYYY-MM-DD`); explicit `null` collapses to `start_date`.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[allow(clippy::option_option)]
    // ALLOW: Distinguishes omitted vs explicit null in PATCH DTO.
    pub end_date: Option<Option<String>>,
    /// Optional updated severity.
    pub severity: Option<String>,
    /// Optional updated context notes (`<= 2000` chars).
    pub notes: Option<String>,
}

/// Helper converting a serde enum to its lowercase `snake_case` wire string.
#[must_use]
pub fn enum_to_wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}
