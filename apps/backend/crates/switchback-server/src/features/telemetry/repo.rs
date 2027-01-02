//! Persistence and timezone port traits for the `telemetry` vertical slice.

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use switchback_domain::{
    Activity, ActivityId, AdherenceStatus, Benchmark, DailyWellness, LapSummary, PhysioZones,
    PlanId, ReadinessSnapshot, SportCategory, StreamChunk, UserId, WorkoutId,
};

use crate::features::telemetry::error::TelemetryError;

/// Opaque keyset pagination cursor ordered by `(local_date DESC, id DESC)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityCursor {
    /// Local calendar date of the last returned item (`YYYY-MM-DD`).
    pub local_date: NaiveDate,
    /// Activity document ID of the last returned item.
    pub id: String,
}

/// Validated filter criteria for querying user activities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityQueryFilter {
    /// Optional inclusive start calendar date.
    pub start_date: Option<NaiveDate>,
    /// Optional inclusive end calendar date.
    pub end_date: Option<NaiveDate>,
    /// Optional canonical sport bucket filter.
    pub sport: Option<SportCategory>,
    /// Optional lowercased search term matched against name and sub-sport.
    pub search: Option<String>,
    /// Clamped page limit (`1..=100`).
    pub limit: usize,
    /// Optional keyset cursor decoded from the request.
    pub cursor: Option<ActivityCursor>,
}

/// Paginated activity result returned by [`TelemetryRepo::list_activities`].
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityPage {
    /// Returned activities ordered by `(local_date DESC, id DESC)`.
    pub items: Vec<Activity>,
    /// Cursor pointing to the last item when `has_more` is `true`.
    pub next_cursor: Option<ActivityCursor>,
    /// Whether additional matching activities exist after this page.
    pub has_more: bool,
    /// Total matching count when cheaply computable.
    pub total_count: Option<u64>,
}

/// Parameter bundle for updating workout-matching linkage fields on an activity.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityMatchUpdate {
    /// Target activity identifier.
    pub activity_id: ActivityId,
    /// Matched training plan identifier.
    pub plan_id: PlanId,
    /// Matched workout session identifier.
    pub workout_id: WorkoutId,
    /// Adherence classification.
    pub status: AdherenceStatus,
    /// Adherence score (`0.0..=1.0`).
    pub score: f64,
    /// Update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Narrow port supplying the user's configured IANA timezone to `telemetry`.
#[async_trait]
pub trait TelemetryUserTzPort: Send + Sync {
    /// Returns the user's configured timezone, defaulting to `UTC` if unknown.
    async fn user_timezone(&self, uid: &UserId) -> Tz;
}

/// Default [`TelemetryUserTzPort`] always returning `UTC`.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultUtcTzPort;

#[async_trait]
impl TelemetryUserTzPort for DefaultUtcTzPort {
    async fn user_timezone(&self, _uid: &UserId) -> Tz {
        Tz::UTC
    }
}

/// Parameters for updating engine-computed load and readiness on a daily wellness document.
#[derive(Debug, Clone, Copy)]
pub struct UpdateWellnessReadinessInput<'a> {
    /// Calendar date of the wellness document.
    pub date: NaiveDate,
    /// Total daily training load (`TSS`).
    pub total_daily_tss: f64,
    /// Engine-computed readiness snapshot.
    pub readiness: &'a ReadinessSnapshot,
    /// Update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Parsed FIT payload and derived metrics persisted atomically by lazy `parse-fit`.
#[derive(Debug, Clone, Copy)]
pub struct ParsedFitEnrichment<'a> {
    /// Target activity identifier.
    pub activity_id: &'a ActivityId,
    /// Ordered telemetry stream chunks to commit first.
    pub chunks: &'a [StreamChunk],
    /// Parsed lap summaries (bounded to `MAX_LAPS = 200`).
    pub laps: &'a [LapSummary],
    /// Seconds accumulated per HR zone.
    pub hr_zones_sec: &'a [i64],
    /// Optional seconds accumulated per power zone.
    pub power_zones_sec: Option<&'a [i64]>,
    /// Optional normalized power in watts computed from power samples.
    pub normalized_power_w: Option<i64>,
    /// Optional peak power in watts.
    pub max_power_w: Option<i64>,
    /// Update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Narrow port fetching raw FIT/ZIP archives from the configured health provider.
#[async_trait]
pub trait TelemetryFitProviderPort: Send + Sync {
    /// Downloads raw `.fit` or `.zip` archive bytes for `activity`.
    ///
    /// # Errors
    /// Returns [`TelemetryError`] mapped from upstream provider failures (`400`, `404`, `429`, `502`).
    async fn download_activity_fit_zip(
        &self,
        uid: &UserId,
        activity: &Activity,
    ) -> Result<Vec<u8>, TelemetryError>;
}

/// Default fail-closed implementation when no provider is wired (unit tests).
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableFitProviderPort;

#[async_trait]
impl TelemetryFitProviderPort for UnavailableFitProviderPort {
    async fn download_activity_fit_zip(
        &self,
        _uid: &UserId,
        _activity: &Activity,
    ) -> Result<Vec<u8>, TelemetryError> {
        Err(TelemetryError::ServiceUnavailable(
            "Health provider FIT downloads are not configured.".to_owned(),
        ))
    }
}

/// Repository abstraction isolating all `telemetry` persistence behind `uid`-scoped methods.
#[async_trait]
pub trait TelemetryRepo: Send + Sync {
    /// Lists daily wellness records in `[start_date, end_date]` ordered ascending by date.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn list_wellness(
        &self,
        uid: &UserId,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<DailyWellness>, TelemetryError>;

    /// Loads a single daily wellness record for `date`.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn get_wellness(
        &self,
        uid: &UserId,
        date: NaiveDate,
    ) -> Result<Option<DailyWellness>, TelemetryError>;

    /// Partially upserts non-null provider wellness fields without wiping absent sections.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn upsert_wellness_partial(
        &self,
        uid: &UserId,
        wellness: &DailyWellness,
    ) -> Result<(), TelemetryError>;

    /// Updates engine-computed `total_daily_tss` and embedded `readiness` on `wellness/{date}`.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn update_wellness_readiness(
        &self,
        uid: &UserId,
        input: &UpdateWellnessReadinessInput<'_>,
    ) -> Result<(), TelemetryError>;

    /// Lists activities matching `filter` using deterministic keyset pagination.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn list_activities(
        &self,
        uid: &UserId,
        filter: &ActivityQueryFilter,
    ) -> Result<ActivityPage, TelemetryError>;

    /// Lists all activities within `[start_date, end_date]` for load, benchmark, and sync recomputation.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn list_all_activities_in_range(
        &self,
        uid: &UserId,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<Activity>, TelemetryError>;

    /// Loads a single activity scoped to `uid`, returning `None` if absent or owned by another user.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn get_activity(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
    ) -> Result<Option<Activity>, TelemetryError>;

    /// Upserts a synced activity while preserving `user_notes`, `perceived_exertion`,
    /// workout matching links, and existing `fit_parsed` / stream metadata.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn upsert_activity_from_sync(
        &self,
        uid: &UserId,
        activity: &Activity,
    ) -> Result<(), TelemetryError>;

    /// Inserts or replaces an activity document (used by manual FIT uploads and seeding).
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn insert_or_replace_activity(
        &self,
        uid: &UserId,
        activity: &Activity,
    ) -> Result<(), TelemetryError>;

    /// Updates workout-matching linkage fields on an activity document.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn update_activity_match(
        &self,
        uid: &UserId,
        update: &ActivityMatchUpdate,
    ) -> Result<(), TelemetryError>;

    /// Commits stream chunks FIRST (`<= 100` writes per batch), marks parent `fit_parsed = true`,
    /// and deletes any trailing stale chunks if chunk count shrank.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure (leaving `fit_parsed = false`).
    async fn replace_activity_streams(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
        chunks: &[StreamChunk],
        updated_at: DateTime<Utc>,
    ) -> Result<(), TelemetryError>;

    /// Persists stream chunks first, then updates `laps`, HR/power zones, NP/max power, and flips
    /// `fit_parsed = true` on `/users/{uid}/activities/{id}`, deleting any stale trailing chunks.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure (leaving `fit_parsed = false`).
    async fn apply_parsed_fit_enrichment(
        &self,
        uid: &UserId,
        enrichment: &ParsedFitEnrichment<'_>,
    ) -> Result<(), TelemetryError>;

    /// Records a sanitized FIT parse failure summary on an activity while keeping `fit_parsed = false`.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn mark_activity_fit_error(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
        sanitized_error: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<(), TelemetryError>;

    /// Loads ordered telemetry stream chunks for an activity.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn get_activity_streams(
        &self,
        uid: &UserId,
        activity_id: &ActivityId,
    ) -> Result<Vec<StreamChunk>, TelemetryError>;

    /// Loads `/users/{uid}/physio_zones/current`.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn get_physio_zones(&self, uid: &UserId) -> Result<Option<PhysioZones>, TelemetryError>;

    /// Upserts `/users/{uid}/physio_zones/current`.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn upsert_physio_zones(
        &self,
        uid: &UserId,
        zones: &PhysioZones,
    ) -> Result<(), TelemetryError>;

    /// Upserts deterministic benchmark snapshots keyed by `{recorded_date}__{metric_key}`.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn upsert_benchmarks(
        &self,
        uid: &UserId,
        benchmarks: &[Benchmark],
    ) -> Result<(), TelemetryError>;

    /// Lists benchmark snapshots optionally bounded to `[start_date, end_date]`.
    ///
    /// # Errors
    /// Returns [`TelemetryError::Storage`] on persistence failure.
    async fn list_benchmarks(
        &self,
        uid: &UserId,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
    ) -> Result<Vec<Benchmark>, TelemetryError>;
}
