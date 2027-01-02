//! Thin Axum HTTP/SSE handlers and `OpenAPI` documentation for `/api/v1/coach/**`.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, HeaderName, HeaderValue};
use axum::http::request::Parts;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use switchback_domain::{ConversationId, ProposalId};
use tokio_stream::StreamExt as _;
use tokio_stream::wrappers::ReceiverStream;
use utoipa::OpenApi;
use uuid::Uuid;

use crate::AppState;
use crate::error::{AppError, FieldError, OptionalValidatedJson, ProblemDetails, ValidatedJson};
use crate::features::coach::error::CoachError;
use crate::features::coach::models::{
    AcceptProposalNoteRequest, CoachAcceptProposalResponse, CoachDismissProposalResponse,
    CoachIntentWire, CoachMessageDto, ConversationDetailResponse, ConversationListResponse,
    ConversationSummaryDto, CreateConversationRequest, DismissProposalReasonRequest, FormCueDto,
    ListConversationsQuery, MessageUsageDto, ProposalCardDto, ProposalDiffDto,
    ProposalRiskScoresDto, RenameConversationRequest, SendMessageRequest, SseDeltaEvent,
    SseDoneEvent, SseErrorEvent, SseFormCueEvent, SseMetaEvent, SseProposalCardEvent,
    SseToolCallEvent, ToolCallSummaryDto,
};
use crate::middleware::{AuthUser, RateLimitTier, RequestMeta};

const SSE_CONTENT_TYPE: &str = "text/event-stream; charset=utf-8";
const SSE_CACHE_CONTROL: &str = "no-cache, no-transform";
static X_ACCEL_BUFFERING: HeaderName = HeaderName::from_static("x-accel-buffering");

/// `OpenAPI` 3.1 schema fragment for the `coach` feature slice.
#[derive(OpenApi)]
#[openapi(
    paths(
        list_conversations,
        create_conversation,
        get_conversation,
        rename_conversation,
        delete_conversation,
        send_message,
        accept_proposal,
        dismiss_proposal,
    ),
    components(schemas(
        CoachIntentWire,
        ConversationSummaryDto,
        ConversationListResponse,
        CreateConversationRequest,
        RenameConversationRequest,
        ConversationDetailResponse,
        CoachMessageDto,
        SendMessageRequest,
        ToolCallSummaryDto,
        ProposalRiskScoresDto,
        ProposalDiffDto,
        ProposalCardDto,
        FormCueDto,
        MessageUsageDto,
        AcceptProposalNoteRequest,
        DismissProposalReasonRequest,
        CoachAcceptProposalResponse,
        CoachDismissProposalResponse,
        SseMetaEvent,
        SseToolCallEvent,
        SseDeltaEvent,
        SseProposalCardEvent,
        SseFormCueEvent,
        SseDoneEvent,
        SseErrorEvent,
        ProblemDetails,
        FieldError,
    )),
    tags((name = "coach", description = "AI Coach conversations, SSE streaming, and inline proposal actions"))
)]
pub struct CoachApiDoc;

/// Optional request observability context extracted from middleware extensions.
pub struct OptionalRequestMeta(pub Option<RequestMeta>);

impl<S: Send + Sync> FromRequestParts<S> for OptionalRequestMeta {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(Ok(Self(parts.extensions.get::<RequestMeta>().cloned())))
    }
}

/// Lists non-archived coach conversations ordered by `updated_at DESC`.
///
/// # Errors
/// Returns [`AppError`] on invalid pagination params or storage failures.
#[utoipa::path(
    get,
    path = "/api/v1/coach/conversations",
    tag = "coach",
    params(ListConversationsQuery),
    responses(
        (status = 200, description = "Paginated conversation list", body = ConversationListResponse),
        (status = 400, description = "Invalid cursor", body = ProblemDetails),
        (status = 422, description = "Invalid limit", body = ProblemDetails),
    )
)]
pub async fn list_conversations(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Query(query): Query<ListConversationsQuery>,
) -> Result<Json<ConversationListResponse>, AppError> {
    let page = state
        .coach_service
        .list_conversations(&user.uid, query)
        .await?;
    Ok(Json(page))
}

/// Creates a new coach conversation (`201 Created` with `messages: []`).
///
/// # Errors
/// Returns [`AppError`] on validation or storage failures.
#[utoipa::path(
    post,
    path = "/api/v1/coach/conversations",
    tag = "coach",
    request_body = CreateConversationRequest,
    responses(
        (status = 201, description = "Conversation created", body = ConversationDetailResponse),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn create_conversation(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    ValidatedJson(body): ValidatedJson<CreateConversationRequest>,
) -> Result<(StatusCode, Json<ConversationDetailResponse>), AppError> {
    let detail = state
        .coach_service
        .create_conversation(&user.uid, body)
        .await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

/// Fetches a conversation and its ordered message transcript (`404` if missing or another user's).
///
/// # Errors
/// Returns [`AppError`] if missing or storage fails.
#[utoipa::path(
    get,
    path = "/api/v1/coach/conversations/{conversation_id}",
    tag = "coach",
    params(("conversation_id" = String, Path, description = "Conversation ID")),
    responses(
        (status = 200, description = "Conversation transcript", body = ConversationDetailResponse),
        (status = 404, description = "Conversation not found", body = ProblemDetails),
    )
)]
pub async fn get_conversation(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(conversation_id): Path<String>,
) -> Result<Json<ConversationDetailResponse>, AppError> {
    let cid = parse_conversation_id(&conversation_id)?;
    let detail = state
        .coach_service
        .get_conversation(&user.uid, &cid)
        .await?;
    Ok(Json(detail))
}

/// Renames an existing conversation (`1..=120` chars).
///
/// # Errors
/// Returns [`AppError`] on validation failure, missing conversation, or storage error.
#[utoipa::path(
    patch,
    path = "/api/v1/coach/conversations/{conversation_id}",
    tag = "coach",
    params(("conversation_id" = String, Path, description = "Conversation ID")),
    request_body = RenameConversationRequest,
    responses(
        (status = 200, description = "Conversation renamed", body = ConversationSummaryDto),
        (status = 404, description = "Conversation not found", body = ProblemDetails),
        (status = 422, description = "Validation failed", body = ProblemDetails),
    )
)]
pub async fn rename_conversation(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(conversation_id): Path<String>,
    ValidatedJson(body): ValidatedJson<RenameConversationRequest>,
) -> Result<Json<ConversationSummaryDto>, AppError> {
    let cid = parse_conversation_id(&conversation_id)?;
    let summary = state
        .coach_service
        .rename_conversation(&user.uid, &cid, body)
        .await?;
    Ok(Json(summary))
}

/// Deletes a conversation and cascades all stored messages (`204 No Content`).
///
/// # Errors
/// Returns [`AppError`] if missing or cascade deletion fails.
#[utoipa::path(
    delete,
    path = "/api/v1/coach/conversations/{conversation_id}",
    tag = "coach",
    params(("conversation_id" = String, Path, description = "Conversation ID")),
    responses(
        (status = 204, description = "Conversation deleted"),
        (status = 404, description = "Conversation not found", body = ProblemDetails),
    )
)]
pub async fn delete_conversation(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    Path(conversation_id): Path<String>,
) -> Result<StatusCode, AppError> {
    let cid = parse_conversation_id(&conversation_id)?;
    state
        .coach_service
        .delete_conversation(&user.uid, &cid)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Streams an AI coach response over Server-Sent Events (`text/event-stream`).
///
/// All pre-stream errors (`401`, `403`, `404`, `422`, `429`) return RFC 7807
/// `application/problem+json` before SSE headers are emitted.
///
/// # Errors
/// Returns [`AppError`] before starting the stream if rate-limited, invalid, or missing.
#[utoipa::path(
    post,
    path = "/api/v1/coach/conversations/{conversation_id}/messages",
    tag = "coach",
    params(("conversation_id" = String, Path, description = "Conversation ID")),
    request_body = SendMessageRequest,
    responses(
        (status = 200, description = "SSE event stream (meta, tool_call, delta, proposal_card, form_cue, done, error)", content_type = "text/event-stream"),
        (status = 404, description = "Conversation not found", body = ProblemDetails),
        (status = 422, description = "Validation failed", body = ProblemDetails),
        (status = 429, description = "Coach stream rate limit exceeded", body = ProblemDetails),
    )
)]
pub async fn send_message(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    OptionalRequestMeta(meta): OptionalRequestMeta,
    Path(conversation_id): Path<String>,
    ValidatedJson(body): ValidatedJson<SendMessageRequest>,
) -> Result<Response, AppError> {
    let decision = state
        .rate_limiter
        .check(RateLimitTier::CoachStream, user.uid.as_str());
    let correlation_id = meta.as_ref().map_or_else(
        || Uuid::new_v4().to_string(),
        |m| {
            m.record_rate_limit(decision);
            m.correlation_id.clone()
        },
    );
    if !decision.allowed {
        return Err(AppError::RateLimited {
            retry_after_secs: decision.retry_after_secs,
        });
    }

    let cid = parse_conversation_id(&conversation_id)?;
    let rx = state
        .coach_service
        .start_message_stream(&user.uid, &cid, body, correlation_id.clone())
        .await?;

    let stream = ReceiverStream::new(rx).map(move |event| {
        let sse_event = event.to_sse_event().unwrap_or_else(|err| {
            let fallback = err.to_sse_error_event(&correlation_id);
            let data = serde_json::to_string(&fallback).unwrap_or_else(|_| "{}".to_owned());
            Event::default().event("error").data(data)
        });
        Ok::<Event, Infallible>(sse_event)
    });

    let mut response = Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keep-alive"),
        )
        .into_response();
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(SSE_CONTENT_TYPE));
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static(SSE_CACHE_CONTROL));
    response
        .headers_mut()
        .insert(&X_ACCEL_BUFFERING, HeaderValue::from_static("no"));
    Ok(response)
}

struct PreparedProposalTarget {
    conversation: ConversationId,
    proposal: ProposalId,
    correlation_id: String,
}

impl PreparedProposalTarget {
    fn as_target(&self) -> crate::features::coach::CoachProposalTarget<'_> {
        crate::features::coach::CoachProposalTarget {
            conversation_id: &self.conversation,
            proposal_id: &self.proposal,
            correlation_id: &self.correlation_id,
        }
    }
}

/// Accepts an adaptive proposal inline within a verified coach conversation.
///
/// # Errors
/// Returns [`AppError`] on missing conversation/proposal (`404`), conflict (`409`), or validation (`422`).
#[utoipa::path(post, path = "/api/v1/coach/conversations/{conversation_id}/proposals/{proposal_id}/accept", tag = "coach",
    params(("conversation_id" = String, Path, description = "Conversation ID"), ("proposal_id" = String, Path, description = "Proposal ID")),
    request_body = Option<AcceptProposalNoteRequest>,
    responses((status = 200, description = "Proposal accepted", body = CoachAcceptProposalResponse), (status = 404, description = "Not found", body = ProblemDetails), (status = 409, description = "Already resolved", body = ProblemDetails))
)]
pub async fn accept_proposal(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    OptionalRequestMeta(meta): OptionalRequestMeta,
    Path(ids): Path<(String, String)>,
    OptionalValidatedJson(body): OptionalValidatedJson<AcceptProposalNoteRequest>,
) -> Result<Json<CoachAcceptProposalResponse>, AppError> {
    let target = prepare_proposal_target(meta.as_ref(), &ids)?;
    let res = state
        .coach_service
        .accept_proposal_in_conversation(&user.uid, &target.as_target(), body)
        .await?;
    Ok(Json(res))
}

/// Dismisses an adaptive proposal inline within a verified coach conversation.
///
/// # Errors
/// Returns [`AppError`] on missing conversation/proposal (`404`), conflict (`409`), or validation (`422`).
#[utoipa::path(post, path = "/api/v1/coach/conversations/{conversation_id}/proposals/{proposal_id}/dismiss", tag = "coach",
    params(("conversation_id" = String, Path, description = "Conversation ID"), ("proposal_id" = String, Path, description = "Proposal ID")),
    request_body = Option<DismissProposalReasonRequest>,
    responses((status = 200, description = "Proposal dismissed", body = CoachDismissProposalResponse), (status = 404, description = "Not found", body = ProblemDetails), (status = 409, description = "Already resolved", body = ProblemDetails))
)]
pub async fn dismiss_proposal(
    State(state): State<Arc<AppState>>,
    user: AuthUser,
    OptionalRequestMeta(meta): OptionalRequestMeta,
    Path(ids): Path<(String, String)>,
    OptionalValidatedJson(body): OptionalValidatedJson<DismissProposalReasonRequest>,
) -> Result<Json<CoachDismissProposalResponse>, AppError> {
    let target = prepare_proposal_target(meta.as_ref(), &ids)?;
    let res = state
        .coach_service
        .dismiss_proposal_in_conversation(&user.uid, &target.as_target(), body)
        .await?;
    Ok(Json(res))
}

fn prepare_proposal_target(
    meta: Option<&crate::middleware::RequestMeta>,
    ids: &(String, String),
) -> Result<PreparedProposalTarget, CoachError> {
    let conversation = parse_conversation_id(&ids.0)?;
    let proposal = parse_proposal_id(&ids.1)?;
    let correlation_id =
        meta.map_or_else(|| Uuid::new_v4().to_string(), |m| m.correlation_id.clone());
    Ok(PreparedProposalTarget {
        conversation,
        proposal,
        correlation_id,
    })
}

fn parse_conversation_id(raw: &str) -> Result<ConversationId, CoachError> {
    ConversationId::new(raw).map_err(|_| CoachError::NotFound("Conversation not found.".to_owned()))
}

fn parse_proposal_id(raw: &str) -> Result<ProposalId, CoachError> {
    ProposalId::new(raw).map_err(|_| CoachError::NotFound("Proposal not found.".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::coach::models::{CoachStreamEvent, SseMetaEvent};
    use switchback_ai::YOUTUBE_SEARCH_PREFIX;

    #[test]
    fn test_coach_api_doc_contains_all_eight_endpoints() {
        let spec = serde_json::to_string(&CoachApiDoc::openapi()).unwrap();
        assert!(spec.contains("/api/v1/coach/conversations"));
        assert!(spec.contains("/api/v1/coach/conversations/{conversation_id}"));
        assert!(spec.contains("/api/v1/coach/conversations/{conversation_id}/messages"));
        assert!(spec.contains(
            "/api/v1/coach/conversations/{conversation_id}/proposals/{proposal_id}/accept"
        ));
        assert!(spec.contains(
            "/api/v1/coach/conversations/{conversation_id}/proposals/{proposal_id}/dismiss"
        ));
    }

    #[test]
    fn test_sse_event_encoding_uses_contract_names() {
        let meta = CoachStreamEvent::Meta(SseMetaEvent {
            conversation_id: "c1".into(),
            user_message_id: "m1".into(),
            assistant_message_id: "m2".into(),
            decision_layer: "mock".into(),
            intent: "modify_plan".into(),
            provider: "mock".into(),
            model: "mock-coach-v1".into(),
            correlation_id: "cid".into(),
        });
        assert_eq!(meta.event_name(), "meta");
        assert!(meta.to_sse_event().is_ok());

        let fc = CoachStreamEvent::FormCue(SseFormCueEvent {
            message_id: "m2".into(),
            exercise: "Glute Bridge".into(),
            cues: vec!["Hold".into()],
            youtube_search_url: format!("{YOUTUBE_SEARCH_PREFIX}glute+bridge"),
        });
        assert_eq!(fc.event_name(), "form_cue");
        assert!(fc.to_sse_event().is_ok());
    }
}
