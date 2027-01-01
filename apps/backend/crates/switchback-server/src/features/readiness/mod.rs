//! Public API and route registration for the `readiness` vertical slice.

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
use axum::routing::get;

use crate::AppState;

pub use error::ReadinessError;
pub use firestore_repo::FirestoreReadinessRepo;
pub use handler::ReadinessApiDoc;
pub use mock_repo::MockReadinessRepo;
pub use models::{
    CreateLifeEventRequest, CreateLifeEventResponse, LifeEventResponse, ReadinessOverviewResponse,
    ReadinessTrendsResponse,
};
pub use repo::{
    EmptyReadinessTelemetryPort, NoopTriagePort, ReadinessRepo, ReadinessTelemetryPort,
    ReadinessTriagePort,
};
pub use service::ReadinessService;

/// Registers `/readiness/**` routes (mounted under `/api/v1` in `router.rs`).
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/readiness/overview", get(handler::get_overview))
        .route("/readiness/trends", get(handler::get_trends))
        .route(
            "/readiness/life-events",
            get(handler::list_life_events).post(handler::create_life_event),
        )
        .route(
            "/readiness/life-events/{event_id}",
            get(handler::get_life_event)
                .patch(handler::update_life_event)
                .delete(handler::delete_life_event),
        )
}
