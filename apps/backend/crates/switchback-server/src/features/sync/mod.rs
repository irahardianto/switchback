//! Public API and route registration for the `sync` vertical slice.

mod backfill;
pub mod error;
pub mod firestore_repo;
pub mod handler;
pub mod logic;
pub mod mock_repo;
pub mod models;
pub mod repo;
pub mod service;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};

use crate::AppState;

pub use error::SyncError;
pub use handler::SyncApiDoc;
pub use repo::{
    NoopProposalSink, NoopSyncReadinessPort, NoopUsageSink, NoopWorkoutsPort, SyncAiResolver,
    SyncJobCursor, SyncLock, SyncProposalSink, SyncReadinessPort, SyncRepo, SyncUsageDelta,
    SyncUsageSink, SyncUserDirectory, SyncWorkoutsPort,
};
pub use service::{SyncService, SyncServiceDeps};

/// Registers `/sync/**` routes (mounted under `/api/v1` in `router.rs`).
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/sync", post(handler::trigger_sync))
        .route(
            "/sync/backfill",
            post(handler::configure_backfill).patch(handler::update_backfill),
        )
        .route("/sync/status", get(handler::get_sync_status))
        .route("/sync/history", get(handler::get_sync_history))
        .route("/sync/jobs/{job_id}", get(handler::get_sync_job))
}

/// Registers `/internal/cron/sync` (mounted at the root router in `router.rs`).
///
/// Authenticated exclusively via Google OIDC JWT (`cron_oidc_verifier`).
pub fn cron_routes() -> Router<Arc<AppState>> {
    Router::new().route("/internal/cron/sync", post(handler::cron_sync))
}
