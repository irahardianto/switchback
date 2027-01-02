//! Public API and route registration for the `telemetry` vertical slice.

pub mod comparison_models;
pub mod error;
mod firestore_queries;
pub mod firestore_repo;
pub mod handler;
pub mod logic;
pub mod mock_repo;
pub mod models;
pub mod repo;
pub mod service;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};

use crate::AppState;

pub use comparison_models::{ComparisonsQuery, TrainingComparisonsResponse};
pub use error::TelemetryError;
pub use handler::TelemetryApiDoc;
pub use repo::{
    ActivityCursor, ActivityMatchUpdate, ActivityPage, ActivityQueryFilter, DefaultUtcTzPort,
    ParsedFitEnrichment, TelemetryFitProviderPort, TelemetryRepo, TelemetryUserTzPort,
    UnavailableFitProviderPort, UpdateWellnessReadinessInput,
};
pub use service::TelemetryService;

/// Registers `/telemetry/**` routes (mounted under `/api/v1` in `router.rs`).
///
/// Applies a route-level [`DefaultBodyLimit`] override exclusively on
/// `POST /telemetry/activities/upload-fit`.
pub fn routes(max_fit_upload_bytes: usize) -> Router<Arc<AppState>> {
    Router::new()
        .route("/telemetry/wellness", get(handler::get_wellness))
        .route("/telemetry/wellness/{date}", get(handler::get_wellness_day))
        .route("/telemetry/biometrics", get(handler::get_biometrics))
        .route("/telemetry/comparisons", get(handler::get_comparisons))
        .route("/telemetry/activities", get(handler::list_activities))
        .route(
            "/telemetry/activities/{activity_id}",
            get(handler::get_activity_detail),
        )
        .route(
            "/telemetry/activities/{activity_id}/parse-fit",
            post(handler::parse_activity_fit),
        )
        .route(
            "/telemetry/activities/{activity_id}/streams",
            get(handler::get_activity_streams),
        )
        .route("/telemetry/benchmarks", get(handler::get_benchmarks))
        .route(
            "/telemetry/activities/upload-fit",
            post(handler::upload_fit).layer(DefaultBodyLimit::max(max_fit_upload_bytes)),
        )
}
