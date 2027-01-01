//! Thin Axum HTTP handlers and `OpenAPI` documentation for `/api/v1/readiness/**`.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use utoipa::OpenApi;

use crate::AppState;
use crate::error::{AppError, FieldError, ProblemDetails, ValidatedJson};
use crate::features::readiness::models::{
    ActiveLifeEventSummaryDto, CreateLifeEventRequest, CreateLifeEventResponse,
    LifeEventListResponse, LifeEventResponse, ListLifeEventsQuery, OverviewQuery,
    ReadinessFactorDto, ReadinessOverviewResponse, ReadinessSignalsDto, ReadinessTrendPointDto,
    ReadinessTrendsResponse, ReadinessTriageDto, TrainingLoadSummaryDto, TrendsQuery,
    UpdateLifeEventRequest,
};
use crate::middleware::AuthUser;

/// `OpenAPI` 3.1 schema fragment for the `readiness` feature slice.
#[derive(OpenApi)]
#[openapi(
    paths(
        get_overview,
        get_trends,
        list_life_events,
        create_life_event,
        get_life_event,
        update_life_event,
        delete_life_event,
    ),
    components(schemas(
        OverviewQuery,
        TrendsQuery,
        ListLifeEventsQuery,
        TrainingLoadSummaryDto,
        ReadinessSignalsDto,
        ReadinessTriageDto,
        ActiveLifeEventSummaryDto,
        ReadinessFactorDto,
        ReadinessOverviewResponse,
        ReadinessTrendPointDto,
        ReadinessTrendsResponse,
        LifeEventResponse,
        LifeEventListResponse,
        CreateLifeEventRequest,
        CreateLifeEventResponse,
        UpdateLifeEventRequest,
        ProblemDetails,
        FieldError,
    )),
    tags((name = "readiness", description = "Daily readiness overview, load trends, and life events"))
)]
pub struct ReadinessApiDoc;

/// Returns unified readiness overview for `?date=YYYY-MM-DD`.
///
/// # Errors
/// Returns [`AppError`] on invalid date or storage/port failures.
#[utoipa::path(
    get,
    path = "/api/v1/readiness/overview",
    tag = "readiness",
    params(("date" = Option<String>, Query, description = "Optional calendar date (YYYY-MM-DD)")),
    responses(
        (status = 200, description = "Readiness overview", body = ReadinessOverviewResponse),
        (status = 422, description = "Invalid date", body = ProblemDetails),
    )
)]
pub async fn get_overview(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<OverviewQuery>,
) -> Result<Json<ReadinessOverviewResponse>, AppError> {
    let overview = state
        .readiness_service
        .get_overview(&user.claims.uid, &query)
        .await?;
    Ok(Json(overview))
}

/// Returns readiness and load trend points across `?days=` (`7..=365`).
///
/// # Errors
/// Returns [`AppError`] on invalid range or storage/port failures.
#[utoipa::path(
    get,
    path = "/api/v1/readiness/trends",
    tag = "readiness",
    params(("days" = Option<i64>, Query, description = "Window length (7..=365, default 30)")),
    responses(
        (status = 200, description = "Readiness trends", body = ReadinessTrendsResponse),
        (status = 422, description = "Invalid days parameter", body = ProblemDetails),
    )
)]
pub async fn get_trends(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<TrendsQuery>,
) -> Result<Json<ReadinessTrendsResponse>, AppError> {
    let trends = state
        .readiness_service
        .get_trends(&user.claims.uid, &query)
        .await?;
    Ok(Json(trends))
}

/// Lists logged life events filtered by optional date range and active flag.
///
/// # Errors
/// Returns [`AppError`] on invalid query filters or storage errors.
#[utoipa::path(
    get,
    path = "/api/v1/readiness/life-events",
    tag = "readiness",
    params(
        ("start_date" = Option<String>, Query, description = "Inclusive start date (YYYY-MM-DD)"),
        ("end_date" = Option<String>, Query, description = "Inclusive end date (YYYY-MM-DD)"),
        ("active_only" = Option<bool>, Query, description = "Filter active events only"),
    ),
    responses(
        (status = 200, description = "List of life events", body = LifeEventListResponse),
        (status = 422, description = "Invalid date filter", body = ProblemDetails),
    )
)]
pub async fn list_life_events(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<ListLifeEventsQuery>,
) -> Result<Json<LifeEventListResponse>, AppError> {
    let events = state
        .readiness_service
        .list_life_events(&user.claims.uid, &query)
        .await?;
    Ok(Json(events))
}

/// Logs a new life event and optionally triggers triage proposal creation.
///
/// # Errors
/// Returns [`AppError`] on validation, storage, or triage failures.
#[utoipa::path(
    post,
    path = "/api/v1/readiness/life-events",
    tag = "readiness",
    request_body = CreateLifeEventRequest,
    responses(
        (status = 201, description = "Created life event", body = CreateLifeEventResponse),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn create_life_event(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    ValidatedJson(body): ValidatedJson<CreateLifeEventRequest>,
) -> Result<(StatusCode, Json<CreateLifeEventResponse>), AppError> {
    let created = state
        .readiness_service
        .create_life_event(&user.claims.uid, body)
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// Returns a single active life event by ID.
///
/// # Errors
/// Returns [`AppError::NotFound`] if missing, inactive, or owned by another user.
#[utoipa::path(
    get,
    path = "/api/v1/readiness/life-events/{event_id}",
    tag = "readiness",
    params(("event_id" = String, Path, description = "Life event identifier")),
    responses(
        (status = 200, description = "Life event detail", body = LifeEventResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
    )
)]
pub async fn get_life_event(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(event_id): Path<String>,
) -> Result<Json<LifeEventResponse>, AppError> {
    let event = state
        .readiness_service
        .get_life_event(&user.claims.uid, &event_id)
        .await?;
    Ok(Json(event))
}

/// Partially updates an active life event.
///
/// # Errors
/// Returns [`AppError::NotFound`] or [`AppError::Validation`].
#[utoipa::path(
    patch,
    path = "/api/v1/readiness/life-events/{event_id}",
    tag = "readiness",
    params(("event_id" = String, Path, description = "Life event identifier")),
    request_body = UpdateLifeEventRequest,
    responses(
        (status = 200, description = "Updated life event", body = LifeEventResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn update_life_event(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(event_id): Path<String>,
    ValidatedJson(body): ValidatedJson<UpdateLifeEventRequest>,
) -> Result<Json<LifeEventResponse>, AppError> {
    let updated = state
        .readiness_service
        .update_life_event(&user.claims.uid, &event_id, body)
        .await?;
    Ok(Json(updated))
}

/// Soft-deletes a life event (`active = false`).
///
/// # Errors
/// Returns [`AppError::NotFound`] if missing or already inactive.
#[utoipa::path(
    delete,
    path = "/api/v1/readiness/life-events/{event_id}",
    tag = "readiness",
    params(("event_id" = String, Path, description = "Life event identifier")),
    responses(
        (status = 204, description = "Soft-deleted"),
        (status = 404, description = "Not found", body = ProblemDetails),
    )
)]
pub async fn delete_life_event(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(event_id): Path<String>,
) -> Result<StatusCode, AppError> {
    state
        .readiness_service
        .delete_life_event(&user.claims.uid, &event_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
