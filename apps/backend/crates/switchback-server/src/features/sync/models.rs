//! Wire DTOs (`snake_case`) for the `sync` vertical slice matching `api_contracts.md` §5.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use switchback_domain::{
    BackfillState, DecisionLayer, RecommendedAction, SyncCounts, SyncJob, SyncStatus, SyncTrigger,
};
use utoipa::{IntoParams, ToSchema};
use validator::Validate;

/// Optional request body for `POST /api/v1/sync`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct TriggerSyncRequest {
    /// Optional inclusive start date (`YYYY-MM-DD`).
    pub start_date: Option<String>,
    /// Optional inclusive end date (`YYYY-MM-DD`).
    pub end_date: Option<String>,
    /// Optional rolling backfill window (`1..=90`, default `7`).
    #[validate(range(min = 1, max = 90))]
    pub backfill_days: Option<u32>,
    /// Whether to download and parse FIT telemetry streams (default `true`).
    pub include_fit_streams: Option<bool>,
    /// Marks this chunk as historical backfill so newer physiological zones,
    /// benchmarks, workout matching, and today-readiness triage/proposals are skipped.
    /// Automatically inferred as `true` whenever `end_date < today - 7d`.
    #[serde(default)]
    pub historical_backfill: Option<bool>,
}

/// Date range object embedded in [`SyncJobResponse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SyncDateRangeDto {
    /// Inclusive start date.
    pub start_date: NaiveDate,
    /// Inclusive end date.
    pub end_date: NaiveDate,
}

/// Execution counter block embedded in [`SyncJobResponse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, ToSchema)]
pub struct SyncCountsDto {
    /// Wellness days inserted or updated.
    pub wellness_days_upserted: i64,
    /// Activities inserted or updated.
    pub activities_upserted: i64,
    /// FIT stream archives parsed.
    pub streams_parsed: i64,
    /// Benchmarks updated.
    pub benchmarks_updated: i64,
    /// Proposals generated.
    pub proposals_created: i64,
}

impl From<SyncCounts> for SyncCountsDto {
    fn from(c: SyncCounts) -> Self {
        Self {
            wellness_days_upserted: c.wellness_days_upserted,
            activities_upserted: c.activities_upserted,
            streams_parsed: c.streams_parsed,
            benchmarks_updated: c.benchmarks_updated,
            proposals_created: c.proposals_created,
        }
    }
}

/// Layer 2 triage summary persisted with a sync job and returned on [`SyncJobResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SyncTriageSummaryDto {
    /// Decision layer (`deterministic`, `jev`, `llm_fallback`, `mock`).
    pub decision_layer: String,
    /// Recommended action (`keep_plan`, `downgrade_today`, `swap_rest`, `restructure_week`).
    pub recommended_action: String,
    /// Estimated overtraining risk probability (`0.0..=1.0`).
    pub overtraining_risk: f64,
}

impl SyncTriageSummaryDto {
    /// Builds a wire summary from canonical domain enums and risk probability.
    #[must_use]
    pub fn from_domain(
        layer: DecisionLayer,
        action: RecommendedAction,
        overtraining_risk: f64,
    ) -> Self {
        Self {
            decision_layer: enum_to_wire(&layer),
            recommended_action: enum_to_wire(&action),
            overtraining_risk,
        }
    }
}

/// Full sync job detail returned by `POST /api/v1/sync` and `GET /api/v1/sync/jobs/{job_id}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SyncJobResponse {
    /// Job UUID identifier (also serves as lease fencing token).
    pub job_id: String,
    /// Trigger source (`manual`, `cron_morning`, `cron_evening`).
    pub trigger: String,
    /// Provider identifier (`garmin_personal_api` or `mock`).
    pub provider: String,
    /// Execution status (`running`, `completed`, `partial`, `failed`).
    pub status: String,
    /// UTC timestamp when the job began.
    pub started_at: DateTime<Utc>,
    /// UTC timestamp when the job finished.
    pub completed_at: Option<DateTime<Utc>>,
    /// Execution duration in milliseconds.
    pub duration_ms: Option<i64>,
    /// Synced local calendar date window.
    pub date_range: SyncDateRangeDto,
    /// Operation counts.
    pub counts: SyncCountsDto,
    /// Optional Layer 2 triage summary.
    pub triage: Option<SyncTriageSummaryDto>,
    /// Non-fatal warnings encountered during sync.
    pub warnings: Vec<String>,
    /// Sanitized error summary (zero secrets).
    pub error_message: Option<String>,
}

impl SyncJobResponse {
    /// Converts a domain [`SyncJob`] plus optional triage summary into the API wire DTO.
    #[must_use]
    pub fn from_job(job: &SyncJob, triage: Option<SyncTriageSummaryDto>) -> Self {
        Self {
            job_id: job.id.as_str().to_owned(),
            trigger: trigger_wire(job.trigger).to_owned(),
            provider: job.provider.clone(),
            status: status_wire(job.status).to_owned(),
            started_at: job.started_at,
            completed_at: job.completed_at,
            duration_ms: job.duration_ms,
            date_range: SyncDateRangeDto {
                start_date: job.start_date,
                end_date: job.end_date,
            },
            counts: SyncCountsDto::from(job.counts),
            triage,
            warnings: job.warnings.clone(),
            error_message: job.error_message.clone(),
        }
    }
}

/// Compact sync job entry used by `GET /api/v1/sync/status` and `GET /api/v1/sync/history`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SyncJobSummary {
    /// Job UUID identifier.
    pub job_id: String,
    /// Trigger source.
    pub trigger: String,
    /// Execution status.
    pub status: String,
    /// Start timestamp (UTC).
    pub started_at: DateTime<Utc>,
    /// Completion timestamp (UTC).
    pub completed_at: Option<DateTime<Utc>>,
    /// Execution duration (ms).
    pub duration_ms: Option<i64>,
    /// Activities inserted or updated.
    pub activities_upserted: i64,
    /// Wellness days inserted or updated.
    pub wellness_days_upserted: i64,
    /// Proposals generated.
    pub proposals_created: i64,
}

impl From<&SyncJob> for SyncJobSummary {
    fn from(job: &SyncJob) -> Self {
        Self {
            job_id: job.id.as_str().to_owned(),
            trigger: trigger_wire(job.trigger).to_owned(),
            status: status_wire(job.status).to_owned(),
            started_at: job.started_at,
            completed_at: job.completed_at,
            duration_ms: job.duration_ms,
            activities_upserted: job.counts.activities_upserted,
            wellness_days_upserted: job.counts.wellness_days_upserted,
            proposals_created: job.counts.proposals_created,
        }
    }
}

/// Progressive multi-year backfill state returned on sync API endpoints.
pub type BackfillStateDto = BackfillState;

/// Request body for `POST /api/v1/sync/backfill`.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct ConfigureBackfillRequest {
    /// Lookback horizon preset in days (`42`, `90`, `365`, `1095`, or `1825`).
    pub horizon_days: u32,
    /// Optional cron background-assist toggle (defaults to `true` when `horizon_days > 42`).
    #[serde(default)]
    pub background_assist: Option<bool>,
}

/// Lifecycle action accepted by `PATCH /api/v1/sync/backfill`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BackfillAction {
    /// Pause an in-progress backfill while keeping cursor and counters intact.
    Pause,
    /// Resume a paused backfill.
    Resume,
    /// Cancel an active or paused backfill, clearing cursor and disabling background assist.
    Cancel,
}

/// Request body for `PATCH /api/v1/sync/backfill`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct UpdateBackfillRequest {
    /// Optional lifecycle action (`pause`, `resume`, or `cancel`).
    #[serde(default)]
    pub action: Option<BackfillAction>,
    /// Optional cron background-assist override.
    #[serde(default)]
    pub background_assist: Option<bool>,
}

/// Response returned by `GET /api/v1/sync/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SyncStatusResponse {
    /// `true` when an active non-expired sync lease is held.
    pub is_running: bool,
    /// Configured provider identifier.
    pub provider: String,
    /// Active provider execution mode (`"mock"` or `"garmin"`).
    pub provider_mode: String,
    /// Whether the provider is ready (always `true` in mock mode; key present in live mode).
    pub provider_connected: bool,
    /// Most recent sync job summary, if any.
    pub last_job: Option<SyncJobSummary>,
    /// Timestamp of the last completed or partial sync job (UTC).
    pub last_successful_sync_at: Option<DateTime<Utc>>,
    /// Latest local calendar date covered by a successful sync.
    pub last_synced_date: Option<NaiveDate>,
    /// Next scheduled morning sync timestamp (UTC).
    pub next_morning_sync_at: DateTime<Utc>,
    /// Next scheduled evening sync timestamp (UTC).
    pub next_evening_sync_at: DateTime<Utc>,
    /// User's configured IANA timezone.
    pub timezone: String,
    /// Optional progressive multi-year backfill state (backward-compatible nullable field).
    pub backfill: Option<BackfillStateDto>,
}

/// Query parameters for `GET /api/v1/sync/history`.
#[derive(Debug, Default, Clone, Deserialize, IntoParams, ToSchema)]
pub struct SyncHistoryQuery {
    /// Page size (`1..=100`, default `20`).
    pub limit: Option<u32>,
    /// Opaque pagination cursor from a previous page's `next_cursor`.
    pub cursor: Option<String>,
}

/// Paginated response envelope for `GET /api/v1/sync/history`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SyncHistoryResponse {
    /// Summary records ordered newest first.
    pub items: Vec<SyncJobSummary>,
    /// Opaque pagination cursor or `null`.
    pub next_cursor: Option<String>,
    /// Whether additional records exist.
    pub has_more: bool,
    /// Total matching count when cheaply available.
    pub total_count: Option<u64>,
}

/// Request body accepted by `POST /internal/cron/sync`.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct CronSyncRequest {
    /// Scheduler slot (`"morning"`, `"evening"`, `"auto"`, `"hourly"`, or `"manual_batch"`).
    pub slot: String,
    /// Optional trigger timestamp from Cloud Scheduler (UTC RFC 3339); defaults to server clock.
    #[serde(default)]
    pub triggered_at: Option<DateTime<Utc>>,
    /// Optional explicit list of UIDs to sync; `null` or omitted selects all due allowlisted users.
    #[serde(default)]
    pub target_uids: Option<Vec<String>>,
}

/// Per-user execution entry inside [`CronSyncResponse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CronUserResultDto {
    /// User identifier.
    pub uid: String,
    /// Per-user outcome (`completed`, `partial`, `failed`, `skipped`).
    pub status: String,
    /// Originating sync job ID if started.
    pub job_id: Option<String>,
}

/// Response returned by `POST /internal/cron/sync`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CronSyncResponse {
    /// Requested scheduler slot.
    pub slot: String,
    /// Number of candidate users inspected.
    pub processed_users: u64,
    /// Number of completed sync jobs.
    pub succeeded: u64,
    /// Number of partial sync jobs.
    pub partial: u64,
    /// Number of failed sync jobs.
    pub failed: u64,
    /// Number of skipped users (disabled, wrong hour, duplicate slot, or active lock).
    pub skipped: u64,
    /// Number of 30-day historical backfill chunks executed during this cron tick.
    pub backfill_chunks_run: u64,
    /// Total batch duration in milliseconds.
    pub duration_ms: i64,
    /// Per-user outcome summaries.
    pub results: Vec<CronUserResultDto>,
}

/// Returns the canonical lowercase wire string for [`SyncTrigger`].
#[must_use]
pub const fn trigger_wire(trigger: SyncTrigger) -> &'static str {
    match trigger {
        SyncTrigger::Manual => "manual",
        SyncTrigger::CronMorning => "cron_morning",
        SyncTrigger::CronEvening => "cron_evening",
    }
}

/// Returns the canonical lowercase wire string for [`SyncStatus`].
#[must_use]
pub const fn status_wire(status: SyncStatus) -> &'static str {
    match status {
        SyncStatus::Running => "running",
        SyncStatus::Completed => "completed",
        SyncStatus::Partial => "partial",
        SyncStatus::Failed => "failed",
        SyncStatus::Skipped => "skipped",
    }
}

fn enum_to_wire<T: Serialize>(val: &T) -> String {
    serde_json::to_value(val)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}
