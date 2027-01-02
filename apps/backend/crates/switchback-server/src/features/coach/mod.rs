//! Public API and route registration for the `coach` vertical slice.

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

pub use error::CoachError;
pub use firestore_repo::FirestoreCoachRepo;
pub use handler::CoachApiDoc;
pub use mock_repo::{MockCoachRepo, ProviderUsageSnapshot, UsageMonthlySnapshot};
pub use models::{
    AcceptProposalOutcome, CoachAcceptProposalResponse, CoachDismissProposalResponse,
    CoachIntentWire, CoachUserContext, CreateProposalToolInput, NewPlanProposalInput,
    ProposalCardDto, ProposalDiffDto, ProposalDiffInput, ProposalRiskScoresDto, UsageDelta,
    proposal_card_from_domain,
};
pub use repo::{
    CoachAiResolver, CoachRepo, CoachToolsPort, ConversationPage, MockCoachAiResolver,
    MockCoachToolsPort, ResolvedCoachAi,
};
pub use service::{CoachProposalTarget, CoachService, EscalatedConversationInput};

/// Registers all 8 `/coach/**` routes (mounted under `/api/v1` in `router.rs`).
pub fn routes() -> Router<Arc<AppState>> {
    rest_routes().merge(sse_routes())
}

/// Registers the 7 non-streaming `/coach/**` REST routes (subject to standard REST timeout and gzip).
pub fn rest_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/coach/conversations",
            get(handler::list_conversations).post(handler::create_conversation),
        )
        .route(
            "/coach/conversations/{conversation_id}",
            get(handler::get_conversation)
                .patch(handler::rename_conversation)
                .delete(handler::delete_conversation),
        )
        .route(
            "/coach/conversations/{conversation_id}/proposals/{proposal_id}/accept",
            post(handler::accept_proposal),
        )
        .route(
            "/coach/conversations/{conversation_id}/proposals/{proposal_id}/dismiss",
            post(handler::dismiss_proposal),
        )
}

/// Registers the Coach SSE streaming route so `router.rs` applies a `55s` timeout without gzip buffering.
pub fn sse_routes() -> Router<Arc<AppState>> {
    Router::new().route(
        "/coach/conversations/{conversation_id}/messages",
        post(handler::send_message),
    )
}
