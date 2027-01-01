//! Public API and route registration for the `plans` vertical slice.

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
use axum::routing::{get, patch, put};

use crate::AppState;

pub use error::PlansError;
pub use firestore_repo::{
    FirestorePlansRepo, decode_plan, decode_workout, encode_plan, encode_workout,
};
pub use handler::PlansApiDoc;
pub use logic::{
    MAX_PROPOSAL_DIFFS, apply_diff_to_plan, apply_diff_to_workout, build_new_workout_from_diff,
    validate_proposal_diffs,
};
pub use mock_repo::MockPlansRepo;
pub use models::{
    CreatePlanRequest, PlanBenchmarksResponse, PlanDetailResponse, PlanListResponse,
    PlannedSessionResponse, PlansScheduleResponse,
};
pub use repo::{
    AppliedDiffResult, DeterministicPlanGeneratorPort, EmptyPlansTelemetryPort, PlanGeneratorPort,
    PlansRepo, PlansTelemetryPort,
};
pub use service::PlansService;

/// Registers `/plans/**` routes (mounted under `/api/v1` in `router.rs`).
///
/// `/plans/schedule` is registered before `/plans/{plan_id}` to avoid path parameter capture.
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/plans",
            get(handler::list_plans).post(handler::create_plan),
        )
        .route("/plans/schedule", get(handler::get_schedule))
        .route(
            "/plans/{plan_id}",
            get(handler::get_plan)
                .patch(handler::update_plan)
                .delete(handler::archive_plan),
        )
        .route("/plans/{plan_id}/priority", put(handler::update_priority))
        .route(
            "/plans/{plan_id}/benchmarks",
            get(handler::get_plan_benchmarks),
        )
        .route(
            "/plans/{plan_id}/sessions/{session_id}",
            patch(handler::update_session),
        )
}
