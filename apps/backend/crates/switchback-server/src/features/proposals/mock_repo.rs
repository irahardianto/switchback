//! Thread-safe in-memory implementation of [`ProposalsRepo`] with serialized atomic accept.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use switchback_domain::{ConversationId, Proposal, ProposalId, ProposalStatus, UserId};
use tokio::sync::Mutex;

use crate::features::plans::PlansRepo;
use crate::features::proposals::error::ProposalsError;
use crate::features::proposals::logic::{self, AcceptDecision};
use crate::features::proposals::repo::{AcceptRepoResult, ProposalListPage, ProposalsRepo};

#[derive(Clone)]
struct StoredProposal {
    proposal: Proposal,
    accepted_request_id: Option<String>,
}

#[derive(Default)]
struct MockProposalsState {
    proposals: BTreeMap<(UserId, ProposalId), StoredProposal>,
}

/// In-memory [`ProposalsRepo`] adapter guaranteeing atomic check+diff+transition on concurrent accepts.
#[derive(Clone)]
pub struct MockProposalsRepo {
    state: Arc<RwLock<MockProposalsState>>,
    tx_lock: Arc<Mutex<()>>,
    plans_repo: Arc<dyn PlansRepo>,
}

impl MockProposalsRepo {
    /// Creates a new [`MockProposalsRepo`] wired to the shared [`PlansRepo`] (e.g., `MockPlansRepo`).
    #[must_use]
    pub fn new(plans_repo: Arc<dyn PlansRepo>) -> Self {
        Self {
            state: Arc::new(RwLock::new(MockProposalsState::default())),
            tx_lock: Arc::new(Mutex::new(())),
            plans_repo,
        }
    }
}

#[async_trait]
impl ProposalsRepo for MockProposalsRepo {
    async fn create_proposal(
        &self,
        uid: &UserId,
        proposal: &Proposal,
    ) -> Result<(), ProposalsError> {
        let mut guard = self.state.write().map_err(|_| {
            ProposalsError::Internal(anyhow::anyhow!("mock proposals lock poisoned"))
        })?;
        guard.proposals.insert(
            (uid.clone(), proposal.id.clone()),
            StoredProposal {
                proposal: proposal.clone(),
                accepted_request_id: None,
            },
        );
        Ok(())
    }

    async fn list_proposals(
        &self,
        uid: &UserId,
        params: &crate::features::proposals::repo::ListProposalsParams<'_>,
    ) -> Result<ProposalListPage, ProposalsError> {
        let crate::features::proposals::repo::ListProposalsParams {
            status,
            plan_id,
            limit,
            cursor,
        } = *params;
        let guard = self.state.read().map_err(|_| {
            ProposalsError::Internal(anyhow::anyhow!("mock proposals lock poisoned"))
        })?;
        let mut matching: Vec<Proposal> = guard
            .proposals
            .iter()
            .filter(|((owner, _), entry)| {
                owner == uid
                    && status.is_none_or(|s| entry.proposal.status == s)
                    && plan_id.is_none_or(|pid| entry.proposal.affected_plan_ids.contains(pid))
            })
            .map(|(_, entry)| entry.proposal.clone())
            .collect();
        matching.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });

        let total_count = i64::try_from(matching.len()).ok();
        let filtered: Vec<Proposal> = match cursor {
            Some(cur) => matching
                .into_iter()
                .filter(|p| {
                    p.created_at < cur.sort
                        || (p.created_at == cur.sort && p.id.as_str() < cur.id.as_str())
                })
                .collect(),
            None => matching,
        };
        let page_size = usize::try_from(limit).unwrap_or(20);
        let has_more = filtered.len() > page_size;
        let items: Vec<Proposal> = filtered.into_iter().take(page_size).collect();
        let next_cursor = if has_more {
            items
                .last()
                .map(|p| logic::encode_cursor(p.created_at, &p.id))
        } else {
            None
        };
        Ok(ProposalListPage {
            items,
            next_cursor,
            has_more,
            total_count,
        })
    }

    async fn get_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
    ) -> Result<Option<Proposal>, ProposalsError> {
        let guard = self.state.read().map_err(|_| {
            ProposalsError::Internal(anyhow::anyhow!("mock proposals lock poisoned"))
        })?;
        Ok(guard
            .proposals
            .get(&(uid.clone(), proposal_id.clone()))
            .map(|e| e.proposal.clone()))
    }

    async fn count_pending(&self, uid: &UserId) -> Result<i64, ProposalsError> {
        let guard = self.state.read().map_err(|_| {
            ProposalsError::Internal(anyhow::anyhow!("mock proposals lock poisoned"))
        })?;
        let count = guard
            .proposals
            .iter()
            .filter(|((owner, _), e)| owner == uid && e.proposal.status == ProposalStatus::Pending)
            .count();
        Ok(i64::try_from(count).unwrap_or(i64::MAX))
    }

    async fn accept_proposal(
        &self,
        uid: &UserId,
        params: &crate::features::proposals::repo::AcceptProposalParams<'_>,
    ) -> Result<AcceptRepoResult, ProposalsError> {
        let crate::features::proposals::repo::AcceptProposalParams {
            proposal_id,
            ref note,
            ref idempotency_key,
            now,
        } = *params;
        // Serialize check -> diff application -> status transition across concurrent callers.
        let _tx_guard = self.tx_lock.lock().await;
        let snapshot = {
            let guard = self.state.read().map_err(|_| {
                ProposalsError::Internal(anyhow::anyhow!("mock proposals lock poisoned"))
            })?;
            guard
                .proposals
                .get(&(uid.clone(), proposal_id.clone()))
                .cloned()
                .ok_or_else(|| ProposalsError::NotFound("Proposal not found.".to_owned()))?
        };

        match logic::decide_accept(
            &snapshot.proposal,
            snapshot.accepted_request_id.as_deref(),
            idempotency_key.as_deref(),
            now,
        )? {
            AcceptDecision::IdempotentReplay => {
                let updated_session_ids = snapshot
                    .proposal
                    .diffs
                    .iter()
                    .filter_map(|d| d.session_id.clone())
                    .collect();
                let updated_plan_ids = snapshot.proposal.affected_plan_ids.clone();
                return Ok(AcceptRepoResult {
                    proposal: snapshot.proposal,
                    updated_plan_ids,
                    updated_session_ids,
                    replayed: true,
                });
            }
            AcceptDecision::Apply => {}
        }

        let applied = self
            .plans_repo
            .apply_proposal_diffs(uid, proposal_id, &snapshot.proposal.diffs, now)
            .await?;

        let mut updated = snapshot.proposal;
        updated.status = ProposalStatus::Accepted;
        // CLONE: retaining optional decision note inside mock proposal record
        updated.decision_note = note.clone().or(updated.decision_note);
        updated.decided_at = Some(now);
        updated.version = updated.version.saturating_add(1);
        updated.updated_at = now;

        {
            let mut guard = self.state.write().map_err(|_| {
                ProposalsError::Internal(anyhow::anyhow!("mock proposals lock poisoned"))
            })?;
            guard.proposals.insert(
                (uid.clone(), proposal_id.clone()),
                StoredProposal {
                    proposal: updated.clone(),
                    // CLONE: retaining optional idempotency key inside mock store entry
                    accepted_request_id: idempotency_key.clone(),
                },
            );
        }

        Ok(AcceptRepoResult {
            proposal: updated,
            updated_plan_ids: applied.updated_plan_ids,
            updated_session_ids: applied.updated_session_ids,
            replayed: false,
        })
    }

    async fn dismiss_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        reason: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<Proposal, ProposalsError> {
        let _tx_guard = self.tx_lock.lock().await;
        let mut guard = self.state.write().map_err(|_| {
            ProposalsError::Internal(anyhow::anyhow!("mock proposals lock poisoned"))
        })?;
        let entry = guard
            .proposals
            .get_mut(&(uid.clone(), proposal_id.clone()))
            .ok_or_else(|| ProposalsError::NotFound("Proposal not found.".to_owned()))?;
        logic::ensure_can_dismiss(&entry.proposal)?;
        entry.proposal.status = ProposalStatus::Dismissed;
        entry.proposal.decision_note = reason.or(entry.proposal.decision_note.take());
        entry.proposal.decided_at = Some(now);
        entry.proposal.version = entry.proposal.version.saturating_add(1);
        entry.proposal.updated_at = now;
        Ok(entry.proposal.clone())
    }

    async fn mark_escalated(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        conversation_id: &ConversationId,
        now: DateTime<Utc>,
    ) -> Result<Proposal, ProposalsError> {
        let _tx_guard = self.tx_lock.lock().await;
        let mut guard = self.state.write().map_err(|_| {
            ProposalsError::Internal(anyhow::anyhow!("mock proposals lock poisoned"))
        })?;
        let entry = guard
            .proposals
            .get_mut(&(uid.clone(), proposal_id.clone()))
            .ok_or_else(|| ProposalsError::NotFound("Proposal not found.".to_owned()))?;
        logic::ensure_can_escalate(&entry.proposal)?;
        entry.proposal.status = ProposalStatus::Escalated;
        entry.proposal.conversation_id = Some(conversation_id.clone());
        entry.proposal.version = entry.proposal.version.saturating_add(1);
        entry.proposal.updated_at = now;
        Ok(entry.proposal.clone())
    }
}
