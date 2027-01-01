//! Persistence and narrow cross-slice port traits for the `readiness` slice.

use async_trait::async_trait;
use chrono::NaiveDate;
use chrono_tz::Tz;
use switchback_domain::{
    Activity, DailyWellness, LifeEvent, LifeEventId, ProposalId, RecoverySensitivity, UserId,
};

use crate::features::readiness::error::ReadinessError;
use crate::features::readiness::models::ReadinessOverviewResponse;

/// Persistence contract for user-scoped life events under `/users/{uid}/life_events/{eventId}`.
#[async_trait]
pub trait ReadinessRepo: Send + Sync {
    /// Lists life events for `uid`, optionally filtered by overlapping window and active status.
    ///
    /// # Errors
    /// Returns [`ReadinessError::Storage`] on persistence failure.
    async fn list_life_events(
        &self,
        uid: &UserId,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
        active_only: bool,
    ) -> Result<Vec<LifeEvent>, ReadinessError>;

    /// Fetches a single life event by ID (including inactive check performed by callers).
    ///
    /// # Errors
    /// Returns [`ReadinessError::Storage`] on persistence failure.
    async fn get_life_event(
        &self,
        uid: &UserId,
        event_id: &LifeEventId,
    ) -> Result<Option<LifeEvent>, ReadinessError>;

    /// Creates or replaces a life event record for `uid`.
    ///
    /// # Errors
    /// Returns [`ReadinessError::Storage`] on persistence failure.
    async fn upsert_life_event(
        &self,
        uid: &UserId,
        event: &LifeEvent,
    ) -> Result<(), ReadinessError>;
}

/// Narrow read port providing telemetry, user preferences, and pending proposal counts.
#[async_trait]
pub trait ReadinessTelemetryPort: Send + Sync {
    /// Returns the athlete's configured IANA timezone (defaults to `UTC`).
    ///
    /// # Errors
    /// Returns [`ReadinessError`] if profile lookup fails.
    async fn get_user_timezone(&self, uid: &UserId) -> Result<Tz, ReadinessError>;

    /// Returns the athlete's recovery adaptation sensitivity setting.
    ///
    /// # Errors
    /// Returns [`ReadinessError`] if settings lookup fails.
    async fn get_recovery_sensitivity(
        &self,
        uid: &UserId,
    ) -> Result<RecoverySensitivity, ReadinessError>;

    /// Lists daily wellness records in `[start, end]`.
    ///
    /// # Errors
    /// Returns [`ReadinessError`] if telemetry lookup fails.
    async fn list_wellness(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<DailyWellness>, ReadinessError>;

    /// Lists activities in `[start, end]`.
    ///
    /// # Errors
    /// Returns [`ReadinessError`] if activity lookup fails.
    async fn list_activities(
        &self,
        uid: &UserId,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<Activity>, ReadinessError>;

    /// Counts currently pending adaptive proposals for `uid`.
    ///
    /// # Errors
    /// Returns [`ReadinessError`] if proposal count lookup fails.
    async fn count_pending_proposals(&self, uid: &UserId) -> Result<i64, ReadinessError>;
}

/// Optional port triggered when creating a life event with `evaluate_proposals = true`.
#[async_trait]
pub trait ReadinessTriagePort: Send + Sync {
    /// Evaluates a newly logged life event and returns a created [`ProposalId`], if any.
    ///
    /// # Errors
    /// Returns [`ReadinessError::Upstream`] or [`ReadinessError::Internal`] on failure.
    async fn evaluate_life_event(
        &self,
        uid: &UserId,
        event: &LifeEvent,
        overview: &ReadinessOverviewResponse,
    ) -> Result<Option<ProposalId>, ReadinessError>;
}

/// Default no-op triage port returning `Ok(None)` when AI triage is not wired.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopTriagePort;

#[async_trait]
impl ReadinessTriagePort for NoopTriagePort {
    async fn evaluate_life_event(
        &self,
        _uid: &UserId,
        _event: &LifeEvent,
        _overview: &ReadinessOverviewResponse,
    ) -> Result<Option<ProposalId>, ReadinessError> {
        Ok(None)
    }
}

/// Default empty telemetry port returning UTC, `Balanced`, empty lists, and zero pending proposals.
#[derive(Debug, Default, Clone, Copy)]
pub struct EmptyReadinessTelemetryPort;

#[async_trait]
impl ReadinessTelemetryPort for EmptyReadinessTelemetryPort {
    async fn get_user_timezone(&self, _uid: &UserId) -> Result<Tz, ReadinessError> {
        Ok(Tz::UTC)
    }

    async fn get_recovery_sensitivity(
        &self,
        _uid: &UserId,
    ) -> Result<RecoverySensitivity, ReadinessError> {
        Ok(RecoverySensitivity::Balanced)
    }

    async fn list_wellness(
        &self,
        _uid: &UserId,
        _start: NaiveDate,
        _end: NaiveDate,
    ) -> Result<Vec<DailyWellness>, ReadinessError> {
        Ok(Vec::new())
    }

    async fn list_activities(
        &self,
        _uid: &UserId,
        _start: NaiveDate,
        _end: NaiveDate,
    ) -> Result<Vec<Activity>, ReadinessError> {
        Ok(Vec::new())
    }

    async fn count_pending_proposals(&self, _uid: &UserId) -> Result<i64, ReadinessError> {
        Ok(0)
    }
}
