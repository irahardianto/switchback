//! Thin Axum HTTP handlers and `OpenAPI` documentation for `/api/v1/plans/**`.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use utoipa::OpenApi;

use crate::AppState;
use crate::error::{AppError, FieldError, ProblemDetails, ValidatedJson};
use crate::features::plans::models::{
    CreatePlanRequest, GoalMetricDto, ListPlansQuery, PlanBenchmarkItemDto, PlanBenchmarksResponse,
    PlanDetailResponse, PlanListResponse, PlanSummaryDto, PlannedSessionResponse,
    PlansScheduleResponse, ScheduleCompletedActivityDto, ScheduleDayDto, ScheduleQuery,
    ScheduleSessionDto, UpdatePlanPriorityRequest, UpdatePlanRequest, UpdateSessionRequest,
};
use crate::middleware::AuthUser;

/// `OpenAPI` 3.1 schema fragment for the `plans` feature slice.
#[derive(OpenApi)]
#[openapi(
    paths(
        list_plans,
        get_schedule,
        create_plan,
        get_plan,
        update_plan,
        update_priority,
        archive_plan,
        get_plan_benchmarks,
        update_session,
    ),
    components(schemas(
        ListPlansQuery,
        ScheduleQuery,
        GoalMetricDto,
        PlanSummaryDto,
        PlanListResponse,
        PlannedSessionResponse,
        PlanDetailResponse,
        ScheduleSessionDto,
        ScheduleCompletedActivityDto,
        ScheduleDayDto,
        PlansScheduleResponse,
        CreatePlanRequest,
        UpdatePlanRequest,
        UpdatePlanPriorityRequest,
        UpdateSessionRequest,
        PlanBenchmarkItemDto,
        PlanBenchmarksResponse,
        ProblemDetails,
        FieldError,
    )),
    tags((name = "plans", description = "Parallel training plans and unified recovery-scaled schedule"))
)]
pub struct PlansApiDoc;

/// Lists user training plans filtered by optional `status` and `kind`.
///
/// # Errors
/// Returns [`AppError`] on invalid query filters or storage failures.
#[utoipa::path(
    get,
    path = "/api/v1/plans",
    tag = "plans",
    params(
        ("status" = Option<String>, Query, description = "active|paused|completed|archived"),
        ("kind" = Option<String>, Query, description = "date_bound|ongoing"),
    ),
    responses(
        (status = 200, description = "List of plans", body = PlanListResponse),
        (status = 422, description = "Invalid filter", body = ProblemDetails),
    )
)]
pub async fn list_plans(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<ListPlansQuery>,
) -> Result<Json<PlanListResponse>, AppError> {
    let plans = state
        .plans_service
        .list_plans(&user.claims.uid, &query)
        .await?;
    Ok(Json(plans))
}

/// Returns the unified multi-plan daily schedule with conflict detection and budget scaling.
///
/// # Errors
/// Returns [`AppError`] on invalid date range or storage/port failures.
#[utoipa::path(
    get,
    path = "/api/v1/plans/schedule",
    tag = "plans",
    params(
        ("start_date" = Option<String>, Query, description = "Inclusive start (YYYY-MM-DD)"),
        ("end_date" = Option<String>, Query, description = "Inclusive end (YYYY-MM-DD)"),
    ),
    responses(
        (status = 200, description = "Unified multi-plan schedule", body = PlansScheduleResponse),
        (status = 422, description = "Invalid date range", body = ProblemDetails),
    )
)]
pub async fn get_schedule(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<ScheduleQuery>,
) -> Result<Json<PlansScheduleResponse>, AppError> {
    let schedule = state
        .plans_service
        .get_schedule(&user.claims.uid, &query)
        .await?;
    Ok(Json(schedule))
}

/// Creates a new training plan (`201 Created`).
///
/// # Errors
/// Returns [`AppError`] on validation (`422`), upstream generator failure (`502`), or storage error.
#[utoipa::path(
    post,
    path = "/api/v1/plans",
    tag = "plans",
    request_body = CreatePlanRequest,
    responses(
        (status = 201, description = "Created plan", body = PlanDetailResponse),
        (status = 422, description = "Validation failed", body = ProblemDetails),
        (status = 502, description = "AI generator failure", body = ProblemDetails),
    )
)]
pub async fn create_plan(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    ValidatedJson(body): ValidatedJson<CreatePlanRequest>,
) -> Result<(StatusCode, Json<PlanDetailResponse>), AppError> {
    let created = state
        .plans_service
        .create_plan(&user.claims.uid, body)
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// Returns a single training plan with scheduled sessions.
///
/// # Errors
/// Returns [`AppError::NotFound`] if missing or owned by another user.
#[utoipa::path(
    get,
    path = "/api/v1/plans/{plan_id}",
    tag = "plans",
    params(("plan_id" = String, Path, description = "Plan identifier")),
    responses(
        (status = 200, description = "Plan detail", body = PlanDetailResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
    )
)]
pub async fn get_plan(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(plan_id): Path<String>,
) -> Result<Json<PlanDetailResponse>, AppError> {
    let plan = state
        .plans_service
        .get_plan(&user.claims.uid, &plan_id)
        .await?;
    Ok(Json(plan))
}

/// Partially updates a training plan and syncs priority changes to future sessions.
///
/// # Errors
/// Returns [`AppError::NotFound`] or [`AppError::Validation`].
#[utoipa::path(
    patch,
    path = "/api/v1/plans/{plan_id}",
    tag = "plans",
    params(("plan_id" = String, Path, description = "Plan identifier")),
    request_body = UpdatePlanRequest,
    responses(
        (status = 200, description = "Updated plan", body = PlanDetailResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn update_plan(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(plan_id): Path<String>,
    ValidatedJson(body): ValidatedJson<UpdatePlanRequest>,
) -> Result<Json<PlanDetailResponse>, AppError> {
    let updated = state
        .plans_service
        .update_plan(&user.claims.uid, &plan_id, body)
        .await?;
    Ok(Json(updated))
}

/// Updates plan priority and mirrors it onto future planned/scheduled workouts.
///
/// # Errors
/// Returns [`AppError::NotFound`] or [`AppError::Validation`].
#[utoipa::path(
    put,
    path = "/api/v1/plans/{plan_id}/priority",
    tag = "plans",
    params(("plan_id" = String, Path, description = "Plan identifier")),
    request_body = UpdatePlanPriorityRequest,
    responses(
        (status = 200, description = "Updated plan priority", body = PlanDetailResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn update_priority(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(plan_id): Path<String>,
    ValidatedJson(body): ValidatedJson<UpdatePlanPriorityRequest>,
) -> Result<Json<PlanDetailResponse>, AppError> {
    let updated = state
        .plans_service
        .update_priority(&user.claims.uid, &plan_id, body)
        .await?;
    Ok(Json(updated))
}

/// Soft-archives a training plan (`status = archived`).
///
/// # Errors
/// Returns [`AppError::NotFound`] if missing or owned by another user.
#[utoipa::path(
    delete,
    path = "/api/v1/plans/{plan_id}",
    tag = "plans",
    params(("plan_id" = String, Path, description = "Plan identifier")),
    responses(
        (status = 204, description = "Soft-archived"),
        (status = 404, description = "Not found", body = ProblemDetails),
    )
)]
pub async fn archive_plan(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(plan_id): Path<String>,
) -> Result<StatusCode, AppError> {
    state
        .plans_service
        .archive_plan(&user.claims.uid, &plan_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns deterministic benchmark projections aligned to the plan's goal metric.
///
/// # Errors
/// Returns [`AppError::NotFound`] or storage/port errors.
#[utoipa::path(
    get,
    path = "/api/v1/plans/{plan_id}/benchmarks",
    tag = "plans",
    params(("plan_id" = String, Path, description = "Plan identifier")),
    responses(
        (status = 200, description = "Plan benchmarks", body = PlanBenchmarksResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
    )
)]
pub async fn get_plan_benchmarks(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(plan_id): Path<String>,
) -> Result<Json<PlanBenchmarksResponse>, AppError> {
    let benchmarks = state
        .plans_service
        .get_plan_benchmarks(&user.claims.uid, &plan_id)
        .await?;
    Ok(Json(benchmarks))
}

/// Partially updates a scheduled workout session within a plan.
///
/// # Errors
/// Returns [`AppError::NotFound`] or [`AppError::Validation`].
#[utoipa::path(
    patch,
    path = "/api/v1/plans/{plan_id}/sessions/{session_id}",
    tag = "plans",
    params(
        ("plan_id" = String, Path, description = "Plan identifier"),
        ("session_id" = String, Path, description = "Session identifier"),
    ),
    request_body = UpdateSessionRequest,
    responses(
        (status = 200, description = "Updated session", body = PlannedSessionResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn update_session(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path((plan_id, session_id)): Path<(String, String)>,
    ValidatedJson(body): ValidatedJson<UpdateSessionRequest>,
) -> Result<Json<PlannedSessionResponse>, AppError> {
    let updated = state
        .plans_service
        .update_session(&user.claims.uid, &plan_id, &session_id, body)
        .await?;
    Ok(Json(updated))
}
