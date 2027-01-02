//! Persistence and escalation port traits for the `proposals` vertical slice.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use switchback_domain::{
    ConversationId, PlanId, Proposal, ProposalId, ProposalStatus, UserId, WorkoutId,
};

use crate::features::proposals::error::ProposalsError;
use crate::features::proposals::logic::ProposalCursor;

/// Result page returned by [`ProposalsRepo::list_proposals`].
#[derive(Debug, Clone, PartialEq)]
pub struct ProposalListPage {
    /// Proposals returned for this page.
    pub items: Vec<Proposal>,
    /// Opaque continuation cursor if more pages exist.
    pub next_cursor: Option<String>,
    /// Whether additional rows follow this page.
    pub has_more: bool,
    /// Optional total matching count.
    pub total_count: Option<i64>,
}

/// Result returned by atomic [`ProposalsRepo::accept_proposal`].
#[derive(Debug, Clone, PartialEq)]
pub struct AcceptRepoResult {
    /// Updated proposal record (`status == Accepted`).
    pub proposal: Proposal,
    /// Distinct plan IDs modified by the proposal diffs.
    pub updated_plan_ids: Vec<PlanId>,
    /// Distinct session IDs modified or created by the proposal diffs.
    pub updated_session_ids: Vec<WorkoutId>,
    /// `true` when satisfied as an idempotent replay with zero schedule writes.
    pub replayed: bool,
}

/// Filter and pagination parameters for [`ProposalsRepo::list_proposals`].
#[derive(Debug, Clone, Copy)]
pub struct ListProposalsParams<'a> {
    /// Optional lifecycle status filter.
    pub status: Option<ProposalStatus>,
    /// Optional affected plan ID filter.
    pub plan_id: Option<&'a PlanId>,
    /// Maximum items to return.
    pub limit: u32,
    /// Optional keyset pagination cursor.
    pub cursor: Option<&'a ProposalCursor>,
}

/// Parameters for atomic [`ProposalsRepo::accept_proposal`].
#[derive(Debug, Clone)]
pub struct AcceptProposalParams<'a> {
    /// Target proposal identifier.
    pub proposal_id: &'a ProposalId,
    /// Optional user decision note.
    pub note: Option<String>,
    /// Optional idempotency token from header.
    pub idempotency_key: Option<String>,
    /// Decision timestamp (UTC).
    pub now: DateTime<Utc>,
}

/// Persistence contract for `/users/{uid}/proposals/**` with transactional accept semantics.
#[async_trait]
pub trait ProposalsRepo: Send + Sync {
    /// Inserts or replaces a proposal document (used by `sync`, `readiness`, and `coach`).
    ///
    /// # Errors
    /// Returns [`ProposalsError::Storage`] on persistence failure.
    async fn create_proposal(
        &self,
        uid: &UserId,
        proposal: &Proposal,
    ) -> Result<(), ProposalsError>;

    /// Lists proposals ordered by `created_at DESC, id DESC` with keyset pagination.
    ///
    /// # Errors
    /// Returns [`ProposalsError::Storage`] on persistence failure.
    async fn list_proposals(
        &self,
        uid: &UserId,
        params: &ListProposalsParams<'_>,
    ) -> Result<ProposalListPage, ProposalsError>;

    /// Fetches a single proposal owned by `uid`.
    ///
    /// # Errors
    /// Returns [`ProposalsError::Storage`] on persistence failure.
    async fn get_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
    ) -> Result<Option<Proposal>, ProposalsError>;

    /// Counts proposals currently in [`ProposalStatus::Pending`] for `uid`.
    ///
    /// # Errors
    /// Returns [`ProposalsError::Storage`] on persistence failure.
    async fn count_pending(&self, uid: &UserId) -> Result<i64, ProposalsError>;

    /// Atomically checks state/expiry/idempotency, applies all diff ops, and marks proposal accepted.
    ///
    /// # Errors
    /// Returns [`ProposalsError::NotFound`], [`ProposalsError::Conflict`], or storage errors.
    async fn accept_proposal(
        &self,
        uid: &UserId,
        params: &AcceptProposalParams<'_>,
    ) -> Result<AcceptRepoResult, ProposalsError>;

    /// Precondition-checked transition from `pending | escalated` to `dismissed`.
    ///
    /// # Errors
    /// Returns [`ProposalsError::NotFound`], [`ProposalsError::Conflict`], or storage errors.
    async fn dismiss_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        reason: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<Proposal, ProposalsError>;

    /// Precondition-checked transition marking a proposal `escalated` with a linked conversation.
    ///
    /// # Errors
    /// Returns [`ProposalsError::NotFound`], [`ProposalsError::Conflict`], or storage errors.
    async fn mark_escalated(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        conversation_id: &ConversationId,
        now: DateTime<Utc>,
    ) -> Result<Proposal, ProposalsError>;
}

/// Narrow port creating or reusing a coach conversation when escalating a proposal.
#[async_trait]
pub trait ProposalEscalationPort: Send + Sync {
    /// Ensures a coach conversation exists for the escalated proposal and returns its ID.
    ///
    /// # Errors
    /// Returns [`ProposalsError`] if conversation creation fails.
    async fn ensure_escalation_conversation(
        &self,
        uid: &UserId,
        proposal: &Proposal,
        initial_message: Option<&str>,
    ) -> Result<ConversationId, ProposalsError>;
}

/// Default escalation port generating a fresh UUID conversation ID until `CoachService` is wired.
#[derive(Debug, Default, Clone, Copy)]
pub struct UuidEscalationPort;

#[async_trait]
impl ProposalEscalationPort for UuidEscalationPort {
    async fn ensure_escalation_conversation(
        &self,
        _uid: &UserId,
        proposal: &Proposal,
        _initial_message: Option<&str>,
    ) -> Result<ConversationId, ProposalsError> {
        Ok(proposal
            .conversation_id
            .clone()
            .unwrap_or_else(ConversationId::generate))
    }
}
