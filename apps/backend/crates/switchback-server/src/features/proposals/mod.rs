//! Public API and route registration for the `proposals` vertical slice.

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

pub use error::ProposalsError;
pub use firestore_repo::FirestoreProposalsRepo;
pub use handler::ProposalsApiDoc;
pub use mock_repo::MockProposalsRepo;
pub use models::{
    AcceptProposalRequest, AcceptProposalResponse, DismissProposalRequest, EscalateProposalRequest,
    EscalateProposalResponse, ProposalListResponse, ProposalResponse,
};
pub use repo::{ProposalEscalationPort, ProposalsRepo, UuidEscalationPort};
pub use service::ProposalsService;

/// Registers `/proposals/**` routes (mounted under `/api/v1` in `router.rs`).
pub fn routes() -> Router<Arc<AppState>> {
    let nested = Router::new()
        .route("/", get(handler::list_proposals))
        .route("/{proposal_id}", get(handler::get_proposal))
        .route("/{proposal_id}/accept", post(handler::accept_proposal))
        .route("/{proposal_id}/dismiss", post(handler::dismiss_proposal))
        .route("/{proposal_id}/escalate", post(handler::escalate_proposal));
    Router::new().nest("/proposals", nested)
}
