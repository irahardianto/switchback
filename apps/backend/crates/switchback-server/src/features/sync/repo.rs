//! Repository and narrow cross-slice port traits for the `sync` vertical slice.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use switchback_ai::SystemOneClient;
use switchback_domain::{
    BackfillState, GarminRegion, LifeEvent, PlannedWorkout, Proposal, ProviderId, SyncJob,
    SyncJobId, SyncTrigger, User, UserId,
};
use switchback_engine::WorkoutMatch;
use zeroize::Zeroizing;

use crate::features::sync::error::SyncError;
use crate::features::sync::models::SyncTriageSummaryDto;

/// Opaque keyset pagination cursor ordered by `(started_at DESC, id DESC)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncJobCursor {
    /// Start timestamp of the last item returned on the previous page.
    pub started_at: DateTime<Utc>,
    /// Job ID of the last item returned on the previous page.
    pub id: String,
}

/// Concurrency lease document stored at `/users/{uid}/sync_locks/current`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncLock {
    /// Fencing token matching the owning [`SyncJobId`].
    pub job_id: SyncJobId,
    /// Trigger source of the owning job.
    pub trigger: SyncTrigger,
    /// UTC acquisition timestamp.
    pub acquired_at: DateTime<Utc>,
    /// UTC expiry timestamp (`acquired_at + 180s`).
    pub lease_expires_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Repository abstraction isolating `sync_locks` and `sync_jobs` persistence.
#[async_trait]
pub trait SyncRepo: Send + Sync {
    /// Atomically acquires `sync_locks/current` (if absent or expired) and inserts the initial
    /// `running` job document. Returns `Ok(false)` when another active lease holds the lock.
    ///
    /// # Errors
    /// Returns [`SyncError::Storage`] on persistence failure.
    async fn acquire_lease_and_start_job(
        &self,
        uid: &UserId,
        job: &SyncJob,
        lease_ttl_secs: i64,
    ) -> Result<bool, SyncError>;

    /// Releases `sync_locks/current` **only if** `lock.job_id == job.id` (fencing token) and
    /// persists the finalized job state and optional triage summary.
    ///
    /// # Errors
    /// Returns [`SyncError::Storage`] on persistence failure.
    async fn release_lease_and_finalize_job(
        &self,
        uid: &UserId,
        job: &SyncJob,
        triage: Option<&SyncTriageSummaryDto>,
    ) -> Result<(), SyncError>;

    /// Reads the current lock document for `uid`.
    ///
    /// # Errors
    /// Returns [`SyncError::Storage`] on persistence failure.
    async fn get_lock(&self, uid: &UserId) -> Result<Option<SyncLock>, SyncError>;

    /// Reads a single sync job record along with its persisted triage summary, if any.
    ///
    /// # Errors
    /// Returns [`SyncError::Storage`] on persistence failure.
    async fn get_job(
        &self,
        uid: &UserId,
        job_id: &SyncJobId,
    ) -> Result<Option<(SyncJob, Option<SyncTriageSummaryDto>)>, SyncError>;

    /// Lists sync job audit records ordered newest-first with opaque keyset pagination.
    ///
    /// # Errors
    /// Returns [`SyncError::Storage`] on persistence failure.
    async fn list_jobs(
        &self,
        uid: &UserId,
        limit: usize,
        cursor: Option<&SyncJobCursor>,
    ) -> Result<(Vec<SyncJob>, Option<SyncJobCursor>, bool, Option<u64>), SyncError>;

    /// Returns the most recent job with `status` in `Completed | Partial`.
    ///
    /// # Errors
    /// Returns [`SyncError::Storage`] on persistence failure.
    async fn get_last_successful_job(&self, uid: &UserId) -> Result<Option<SyncJob>, SyncError>;
}

/// Narrow port allowing `sync` to inspect users, cron watermarks, and decrypted BYOK keys
/// without importing `features::auth` internals.
#[async_trait]
pub trait SyncUserDirectory: Send + Sync {
    /// Loads a user record by UID.
    ///
    /// # Errors
    /// Returns [`SyncError`] on underlying storage failure.
    async fn get_user(&self, uid: &UserId) -> Result<Option<User>, SyncError>;

    /// Updates `last_cron_slot` and `last_cron_sync_at` on `/users/{uid}`.
    ///
    /// # Errors
    /// Returns [`SyncError`] on underlying storage failure.
    async fn update_cron_watermark(
        &self,
        uid: &UserId,
        slot: &str,
        synced_at: DateTime<Utc>,
    ) -> Result<(), SyncError>;

    /// Updates `/users/{uid}.backfill` and `updated_at` using a narrow field mask.
    ///
    /// # Errors
    /// Returns [`SyncError`] on underlying storage failure.
    async fn update_backfill_state(
        &self,
        uid: &UserId,
        backfill: Option<&BackfillState>,
        updated_at: DateTime<Utc>,
    ) -> Result<(), SyncError>;

    /// Lists all allowlisted users with `auto_sync_enabled == true`.
    ///
    /// # Errors
    /// Returns [`SyncError`] on underlying storage failure.
    async fn list_cron_enabled_users(&self) -> Result<Vec<User>, SyncError>;

    /// Decrypts a BYOK secret into a zeroizing buffer without logging key material.
    ///
    /// # Errors
    /// Returns [`SyncError`] on crypto or storage failure.
    async fn decrypt_key(
        &self,
        uid: &UserId,
        provider: ProviderId,
    ) -> Result<Option<(Zeroizing<String>, Option<GarminRegion>)>, SyncError>;
}

/// Narrow sink for persisting adaptive proposals emitted by sync triage.
#[async_trait]
pub trait SyncProposalSink: Send + Sync {
    /// Stores a newly created proposal scoped to `uid`.
    ///
    /// # Errors
    /// Returns [`SyncError`] on persistence failure.
    async fn create_proposal(&self, uid: &UserId, proposal: &Proposal) -> Result<(), SyncError>;
}

/// Default no-op [`SyncProposalSink`] used before cross-slice wiring.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopProposalSink;

#[async_trait]
impl SyncProposalSink for NoopProposalSink {
    async fn create_proposal(&self, _uid: &UserId, _proposal: &Proposal) -> Result<(), SyncError> {
        Ok(())
    }
}

/// Atomic usage increments reported after each sync run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncUsageDelta {
    /// `true` when triggered by Cloud Scheduler cron.
    pub is_cron: bool,
    /// Outbound health provider HTTP requests performed.
    pub provider_requests: i64,
    /// FIT archives successfully parsed.
    pub fit_files_parsed: i64,
    /// Adaptive proposals generated.
    pub proposals_generated: i64,
    /// Layer 2 Jev requests issued.
    pub jev_requests: i64,
    /// Layer 2 Jev input tokens consumed.
    pub jev_input_tokens: i64,
    /// Layer 2 Jev output tokens consumed.
    pub jev_output_tokens: i64,
    /// Estimated Layer 2 Jev cost in integer micro-USD.
    pub jev_cost_micro_usd: i64,
}

/// Narrow sink for recording monthly usage increments (`usage_monthly/{YYYY-MM}`).
#[async_trait]
pub trait SyncUsageSink: Send + Sync {
    /// Atomically records usage counters for `uid`.
    ///
    /// # Errors
    /// Returns [`SyncError`] on persistence failure.
    async fn record_sync_usage(&self, uid: &UserId, delta: SyncUsageDelta)
    -> Result<(), SyncError>;
}

/// Default no-op [`SyncUsageSink`] used before cross-slice wiring.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopUsageSink;

#[async_trait]
impl SyncUsageSink for NoopUsageSink {
    async fn record_sync_usage(
        &self,
        _uid: &UserId,
        _delta: SyncUsageDelta,
    ) -> Result<(), SyncError> {
        Ok(())
    }
}

/// Narrow port allowing `sync` to load planned workouts for matching and fatigue triage.
#[async_trait]
pub trait SyncWorkoutsPort: Send + Sync {
    /// Lists scheduled workouts for `uid` within `[start_date, end_date]`.
    ///
    /// # Errors
    /// Returns [`SyncError`] on persistence failure.
    async fn list_workouts_in_range(
        &self,
        uid: &UserId,
        start_date: NaiveDate,
        end_date: NaiveDate,
    ) -> Result<Vec<PlannedWorkout>, SyncError>;

    /// Applies matched activity linkages back onto planned workout records.
    ///
    /// # Errors
    /// Returns [`SyncError`] on persistence failure.
    async fn apply_matches(&self, uid: &UserId, matches: &[WorkoutMatch]) -> Result<(), SyncError>;
}

/// Default no-op [`SyncWorkoutsPort`] used before cross-slice wiring.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopWorkoutsPort;

#[async_trait]
impl SyncWorkoutsPort for NoopWorkoutsPort {
    async fn list_workouts_in_range(
        &self,
        _uid: &UserId,
        _start_date: NaiveDate,
        _end_date: NaiveDate,
    ) -> Result<Vec<PlannedWorkout>, SyncError> {
        Ok(Vec::new())
    }

    async fn apply_matches(
        &self,
        _uid: &UserId,
        _matches: &[WorkoutMatch],
    ) -> Result<(), SyncError> {
        Ok(())
    }
}

/// Per-user Layer 2 System One resolver invoked during sync triage.
///
/// In `AI_MODE=live`, returns `Ok(None)` when no live Jev, Gemini, or `OpenRouter` key is
/// configured so sync skips Layer 2 triage cleanly instead of falling back to mocks.
#[async_trait]
pub trait SyncAiResolver: Send + Sync {
    /// Resolves `(client, model_id)` scoped to `uid`, or `Ok(None)` if unavailable.
    async fn resolve_system_one(
        &self,
        uid: &UserId,
    ) -> Result<Option<(Arc<dyn SystemOneClient>, String)>, SyncError>;
}

/// Narrow read port providing active life events for consistent readiness scoring during sync.
#[async_trait]
pub trait SyncReadinessPort: Send + Sync {
    /// Lists active life events overlapping `date`.
    ///
    /// # Errors
    /// Returns [`SyncError`] on persistence failure.
    async fn list_active_life_events(
        &self,
        uid: &UserId,
        date: NaiveDate,
    ) -> Result<Vec<LifeEvent>, SyncError>;
}

/// Default no-op [`SyncReadinessPort`] returning no active life events.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopSyncReadinessPort;

#[async_trait]
impl SyncReadinessPort for NoopSyncReadinessPort {
    async fn list_active_life_events(
        &self,
        _uid: &UserId,
        _date: NaiveDate,
    ) -> Result<Vec<LifeEvent>, SyncError> {
        Ok(Vec::new())
    }
}
