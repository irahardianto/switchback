//! Thin Axum HTTP handlers and `OpenAPI` documentation for `/api/v1/proposals/**`.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use utoipa::OpenApi;

use crate::AppState;
use crate::error::{AppError, FieldError, OptionalValidatedJson, ProblemDetails};
use crate::features::proposals::models::{
    AcceptProposalRequest, AcceptProposalResponse, DismissProposalRequest, EscalateProposalRequest,
    EscalateProposalResponse, ListProposalsQuery, ProposalDiffDto, ProposalListResponse,
    ProposalResponse, ProposalRiskScoresDto,
};
use crate::middleware::AuthUser;

/// `OpenAPI` 3.1 schema fragment for the `proposals` feature slice.
#[derive(OpenApi)]
#[openapi(
    paths(
        list_proposals,
        get_proposal,
        accept_proposal,
        dismiss_proposal,
        escalate_proposal,
    ),
    components(schemas(
        ListProposalsQuery,
        ProposalRiskScoresDto,
        ProposalDiffDto,
        ProposalResponse,
        ProposalListResponse,
        AcceptProposalRequest,
        AcceptProposalResponse,
        DismissProposalRequest,
        EscalateProposalRequest,
        EscalateProposalResponse,
        ProblemDetails,
        FieldError,
    )),
    tags((name = "proposals", description = "Adaptive plan adjustment proposals with atomic accept"))
)]
pub struct ProposalsApiDoc;

/// Lists paginated adaptive proposals for the authenticated athlete.
///
/// # Errors
/// Returns [`AppError`] on invalid query filters/cursor or storage errors.
#[utoipa::path(
    get,
    path = "/api/v1/proposals",
    tag = "proposals",
    params(
        ("status" = Option<String>, Query, description = "pending|accepted|dismissed|escalated|superseded|expired"),
        ("plan_id" = Option<String>, Query, description = "Filter by affected plan ID"),
        ("limit" = Option<u32>, Query, description = "Page size (1..=100, default 20)"),
        ("cursor" = Option<String>, Query, description = "Opaque continuation cursor"),
    ),
    responses(
        (status = 200, description = "Paginated proposals", body = ProposalListResponse),
        (status = 422, description = "Invalid filter or cursor", body = ProblemDetails),
    )
)]
pub async fn list_proposals(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<ListProposalsQuery>,
) -> Result<Json<ProposalListResponse>, AppError> {
    let page = state
        .proposals_service
        .list_proposals(&user.claims.uid, &query)
        .await?;
    Ok(Json(page))
}

/// Returns a single adaptive proposal by ID.
///
/// # Errors
/// Returns [`AppError::NotFound`] if missing or owned by another user.
#[utoipa::path(
    get,
    path = "/api/v1/proposals/{proposal_id}",
    tag = "proposals",
    params(("proposal_id" = String, Path, description = "Proposal identifier")),
    responses(
        (status = 200, description = "Proposal detail", body = ProposalResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
    )
)]
pub async fn get_proposal(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(proposal_id): Path<String>,
) -> Result<Json<ProposalResponse>, AppError> {
    let proposal = state
        .proposals_service
        .get_proposal(&user.claims.uid, &proposal_id)
        .await?;
    Ok(Json(proposal))
}

/// Atomically accepts a proposal and applies all allowlisted diffs.
///
/// Supports optional `Idempotency-Key` header for safe replay (`200 OK` without duplicate writes).
///
/// # Errors
/// Returns [`AppError::NotFound`], [`AppError::Conflict`], or [`AppError::Validation`].
#[utoipa::path(
    post,
    path = "/api/v1/proposals/{proposal_id}/accept",
    tag = "proposals",
    params(
        ("proposal_id" = String, Path, description = "Proposal identifier"),
        ("Idempotency-Key" = Option<String>, Header, description = "Optional replay-safe idempotency key"),
    ),
    request_body = Option<AcceptProposalRequest>,
    responses(
        (status = 200, description = "Accepted proposal", body = AcceptProposalResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
        (status = 409, description = "Already decided or expired", body = ProblemDetails),
    )
)]
pub async fn accept_proposal(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(proposal_id): Path<String>,
    headers: HeaderMap,
    OptionalValidatedJson(body): OptionalValidatedJson<AcceptProposalRequest>,
) -> Result<Json<AcceptProposalResponse>, AppError> {
    let idem_key = match headers.get("idempotency-key") {
        Some(value) => Some(
            value
                .to_str()
                .map_err(|_| AppError::Validation {
                    detail: "One or more request fields failed validation.".to_owned(),
                    errors: vec![FieldError {
                        field: "Idempotency-Key".to_owned(),
                        code: "invalid_header".to_owned(),
                        message: "Idempotency-Key must be valid ASCII text".to_owned(),
                    }],
                })?
                .to_owned(),
        ),
        None => None,
    };
    let accepted = state
        .proposals_service
        .accept_proposal(&user.claims.uid, &proposal_id, body.note, idem_key)
        .await?;
    Ok(Json(accepted))
}

/// Dismisses a `pending` or `escalated` proposal.
///
/// # Errors
/// Returns [`AppError::NotFound`] or [`AppError::Conflict`].
#[utoipa::path(
    post,
    path = "/api/v1/proposals/{proposal_id}/dismiss",
    tag = "proposals",
    params(("proposal_id" = String, Path, description = "Proposal identifier")),
    request_body = Option<DismissProposalRequest>,
    responses(
        (status = 200, description = "Dismissed proposal", body = ProposalResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
        (status = 409, description = "Already decided", body = ProblemDetails),
    )
)]
pub async fn dismiss_proposal(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(proposal_id): Path<String>,
    OptionalValidatedJson(body): OptionalValidatedJson<DismissProposalRequest>,
) -> Result<Json<ProposalResponse>, AppError> {
    let dismissed = state
        .proposals_service
        .dismiss_proposal(&user.claims.uid, &proposal_id, body.reason)
        .await?;
    Ok(Json(dismissed))
}

/// Escalates a proposal into a linked AI coach conversation.
///
/// # Errors
/// Returns [`AppError::NotFound`] or [`AppError::Conflict`].
#[utoipa::path(
    post,
    path = "/api/v1/proposals/{proposal_id}/escalate",
    tag = "proposals",
    params(("proposal_id" = String, Path, description = "Proposal identifier")),
    request_body = Option<EscalateProposalRequest>,
    responses(
        (status = 200, description = "Escalated proposal", body = EscalateProposalResponse),
        (status = 404, description = "Not found", body = ProblemDetails),
        (status = 409, description = "Cannot escalate decided/expired proposal", body = ProblemDetails),
    )
)]
pub async fn escalate_proposal(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(proposal_id): Path<String>,
    OptionalValidatedJson(body): OptionalValidatedJson<EscalateProposalRequest>,
) -> Result<Json<EscalateProposalResponse>, AppError> {
    let escalated = state
        .proposals_service
        .escalate_proposal(&user.claims.uid, &proposal_id, body.message)
        .await?;
    Ok(Json(escalated))
}
