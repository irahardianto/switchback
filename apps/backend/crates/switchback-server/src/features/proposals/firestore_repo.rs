//! Cloud Firestore v1 REST implementation of [`ProposalsRepo`] using `readWrite` transactions.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::json;
use switchback_domain::{
    ConversationId, DecisionLayer, LifeEventId, PlanId, PlanPriority, Proposal, ProposalDiff,
    ProposalDiffOp, ProposalId, ProposalStatus, ProposalTrigger, RecommendedAction, SyncJobId,
    UserId, WorkoutId,
};

use crate::features::plans::{
    apply_diff_to_plan, apply_diff_to_workout, build_new_workout_from_diff, decode_plan,
    decode_workout, encode_plan, encode_workout, validate_proposal_diffs,
};
use crate::features::proposals::error::ProposalsError;
use crate::features::proposals::logic::{self, AcceptDecision};
use crate::features::proposals::models::enum_to_wire;
use crate::features::proposals::repo::{AcceptRepoResult, ProposalListPage, ProposalsRepo};
use crate::firestore::{
    CommitOp, DocumentPrecondition, FirestoreClient, FirestoreDocMeta, FirestoreDocument,
    FirestoreError, FsValue, TxWrite,
};

const MAX_TX_RETRIES: usize = 3;
const TX_BACKOFF_MS: [u64; MAX_TX_RETRIES] = [50, 150, 350];

struct AcceptTxParams<'a> {
    tx: &'a str,
    uid: &'a UserId,
    proposal_id: &'a ProposalId,
    note: Option<&'a str>,
    idempotency_key: Option<&'a str>,
    now: DateTime<Utc>,
}

/// Firestore-backed repository implementing transactional proposal accept with optimistic retries.
#[derive(Clone)]
pub struct FirestoreProposalsRepo {
    client: Arc<FirestoreClient>,
}

impl FirestoreProposalsRepo {
    /// Constructs a new [`FirestoreProposalsRepo`].
    #[must_use]
    pub fn new(client: Arc<FirestoreClient>) -> Self {
        Self { client }
    }

    async fn try_accept_tx(
        &self,
        uid: &UserId,
        params: &crate::features::proposals::repo::AcceptProposalParams<'_>,
    ) -> Result<AcceptRepoResult, TxOutcomeError> {
        let crate::features::proposals::repo::AcceptProposalParams {
            proposal_id,
            ref note,
            ref idempotency_key,
            now,
        } = *params;
        let tx = self
            .client
            .begin_transaction()
            .await
            .map_err(TxOutcomeError::from)?;
        let result = self
            .execute_accept_inside_tx(&AcceptTxParams {
                tx: &tx,
                uid,
                proposal_id,
                note: note.as_deref(),
                idempotency_key: idempotency_key.as_deref(),
                now,
            })
            .await;
        if result.is_err() {
            let _ = self.client.rollback_transaction(&tx).await;
        }
        result
    }

    async fn execute_accept_inside_tx(
        &self,
        params: &AcceptTxParams<'_>,
    ) -> Result<AcceptRepoResult, TxOutcomeError> {
        let AcceptTxParams {
            tx,
            uid,
            proposal_id,
            note,
            idempotency_key,
            now,
        } = *params;
        let prop_path = format!("users/{uid}/proposals/{proposal_id}");
        let prop_meta = self
            .client
            .batch_get_documents(std::slice::from_ref(&prop_path), Some(tx))
            .await
            .map_err(TxOutcomeError::from)?
            .into_iter()
            .next()
            .flatten()
            .ok_or_else(|| {
                TxOutcomeError::Fatal(ProposalsError::NotFound("Proposal not found.".to_owned()))
            })?;

        let (mut proposal, accepted_req_id) =
            decode_proposal_with_meta(&prop_meta.document).map_err(TxOutcomeError::Fatal)?;

        match logic::decide_accept(&proposal, accepted_req_id.as_deref(), idempotency_key, now)
            .map_err(TxOutcomeError::Fatal)?
        {
            AcceptDecision::IdempotentReplay => {
                let updated_session_ids = proposal
                    .diffs
                    .iter()
                    .filter_map(|d| d.session_id.clone())
                    .collect();
                let updated_plan_ids = proposal.affected_plan_ids.clone();
                return Ok(AcceptRepoResult {
                    proposal,
                    updated_plan_ids,
                    updated_session_ids,
                    replayed: true,
                });
            }
            AcceptDecision::Apply => {}
        }

        validate_proposal_diffs(&proposal.diffs)
            .map_err(|e| TxOutcomeError::Fatal(ProposalsError::from(e)))?;

        let (mut writes, updated_plan_ids, updated_session_ids) =
            self.build_diff_tx_writes(tx, uid, &proposal, now).await?;

        proposal.status = ProposalStatus::Accepted;
        proposal.decision_note = note.map(str::to_owned).or(proposal.decision_note);
        proposal.decided_at = Some(now);
        proposal.version = proposal.version.saturating_add(1);
        proposal.updated_at = now;

        writes.push(build_proposal_status_write(
            &prop_path,
            &prop_meta,
            &proposal,
            uid,
            idempotency_key,
        ));

        self.client
            .commit_tx_writes(&writes, Some(tx))
            .await
            .map_err(|err| match err {
                FirestoreError::Http {
                    status: Some(409), ..
                } => TxOutcomeError::Contention,
                other => TxOutcomeError::Fatal(ProposalsError::Storage(other)),
            })?;

        Ok(AcceptRepoResult {
            proposal,
            updated_plan_ids,
            updated_session_ids,
            replayed: false,
        })
    }

    async fn build_diff_tx_writes(
        &self,
        tx: &str,
        uid: &UserId,
        proposal: &Proposal,
        now: DateTime<Utc>,
    ) -> Result<(Vec<TxWrite>, Vec<PlanId>, Vec<WorkoutId>), TxOutcomeError> {
        let target_paths =
            collect_validated_target_paths(uid, &proposal.diffs).map_err(TxOutcomeError::Fatal)?;
        let fetched = self
            .client
            .batch_get_documents(&target_paths, Some(tx))
            .await
            .map_err(TxOutcomeError::from)?;

        let mut docs_by_path: BTreeMap<String, FirestoreDocMeta> = BTreeMap::new();
        for (path, opt_meta) in target_paths.into_iter().zip(fetched) {
            if let Some(meta) = opt_meta {
                docs_by_path.insert(path, meta);
            }
        }

        let mut acc = DiffTxAccumulator {
            uid,
            proposal_id: &proposal.id,
            now,
            docs_by_path: &docs_by_path,
            writes: Vec::with_capacity(proposal.diffs.len() + 1),
            touched_plans: BTreeSet::new(),
            touched_sessions: BTreeSet::new(),
        };

        for diff in &proposal.diffs {
            acc.apply_diff(diff).map_err(TxOutcomeError::Fatal)?;
        }

        Ok((
            acc.writes,
            acc.touched_plans.into_iter().collect(),
            acc.touched_sessions.into_iter().collect(),
        ))
    }
}

enum TxOutcomeError {
    Contention,
    Fatal(ProposalsError),
}

impl From<FirestoreError> for TxOutcomeError {
    fn from(err: FirestoreError) -> Self {
        match err {
            FirestoreError::Http {
                status: Some(409), ..
            } => Self::Contention,
            other => Self::Fatal(ProposalsError::Storage(other)),
        }
    }
}

#[async_trait]
impl ProposalsRepo for FirestoreProposalsRepo {
    async fn create_proposal(
        &self,
        uid: &UserId,
        proposal: &Proposal,
    ) -> Result<(), ProposalsError> {
        let path = format!("users/{uid}/proposals/{}", proposal.id);
        let fields = encode_proposal(proposal, None, None);
        self.client.upsert_document(&path, &fields, None).await?;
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
        let parent = format!("users/{uid}");
        let mut query = json!({
            "from": [{ "collectionId": "proposals" }],
            "orderBy": [{ "field": { "fieldPath": "created_at" }, "direction": "DESCENDING" }]
        });
        if let Some(st) = status {
            query["where"] = json!({
                "fieldFilter": {
                    "field": { "fieldPath": "status" },
                    "op": "EQUAL",
                    "value": { "stringValue": enum_to_wire(&st) }
                }
            });
        }
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut matching = Vec::with_capacity(docs.len());
        for doc in &docs {
            let (proposal, _) = decode_proposal_with_meta(doc)?;
            if let Some(pid) = plan_id
                && !proposal.affected_plan_ids.contains(pid)
            {
                continue;
            }
            matching.push(proposal);
        }
        matching.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });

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
            total_count: None,
        })
    }

    async fn get_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
    ) -> Result<Option<Proposal>, ProposalsError> {
        let path = format!("users/{uid}/proposals/{proposal_id}");
        match self.client.get_document(&path).await? {
            Some(doc) => Ok(Some(decode_proposal_with_meta(&doc)?.0)),
            None => Ok(None),
        }
    }

    async fn count_pending(&self, uid: &UserId) -> Result<i64, ProposalsError> {
        let parent = format!("users/{uid}");
        let query = json!({
            "from": [{ "collectionId": "proposals" }],
            "where": {
                "fieldFilter": {
                    "field": { "fieldPath": "status" },
                    "op": "EQUAL",
                    "value": { "stringValue": "pending" }
                }
            }
        });
        let docs = self.client.run_query(Some(&parent), &query).await?;
        Ok(i64::try_from(docs.len()).unwrap_or(i64::MAX))
    }

    async fn accept_proposal(
        &self,
        uid: &UserId,
        params: &crate::features::proposals::repo::AcceptProposalParams<'_>,
    ) -> Result<AcceptRepoResult, ProposalsError> {
        for delay_ms in TX_BACKOFF_MS
            .into_iter()
            .map(Some)
            .chain(std::iter::once(None))
        {
            match self.try_accept_tx(uid, params).await {
                Ok(res) => return Ok(res),
                Err(TxOutcomeError::Fatal(err)) => return Err(err),
                Err(TxOutcomeError::Contention) => {
                    if let Some(ms) = delay_ms {
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                    } else {
                        return Err(ProposalsError::Conflict(
                            "proposal update conflicted with a concurrent modification".to_owned(),
                        ));
                    }
                }
            }
        }
        Err(ProposalsError::Conflict(
            "proposal transaction exhausted retries".to_owned(),
        ))
    }

    async fn dismiss_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        reason: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<Proposal, ProposalsError> {
        let path = format!("users/{uid}/proposals/{proposal_id}");
        let meta = self
            .client
            .get_document_with_meta(&path)
            .await?
            .ok_or_else(|| ProposalsError::NotFound("Proposal not found.".to_owned()))?;
        let (mut proposal, _) = decode_proposal_with_meta(&meta.document)?;
        logic::ensure_can_dismiss(&proposal)?;

        proposal.status = ProposalStatus::Dismissed;
        proposal.decision_note = reason.clone().or(proposal.decision_note);
        proposal.decided_at = Some(now);
        proposal.version = proposal.version.saturating_add(1);
        proposal.updated_at = now;

        let mut fields = BTreeMap::new();
        fields.insert("status".to_owned(), FsValue::String("dismissed".to_owned()));
        fields.insert(
            "dismiss_reason".to_owned(),
            reason.map_or(FsValue::Null, FsValue::String),
        );
        fields.insert("resolved_at".to_owned(), FsValue::Timestamp(now));
        fields.insert(
            "resolved_by".to_owned(),
            FsValue::String(uid.as_str().to_owned()),
        );
        fields.insert("version".to_owned(), FsValue::Integer(proposal.version));
        fields.insert("updated_at".to_owned(), FsValue::Timestamp(now));

        let precondition = meta.update_time.map_or(
            DocumentPrecondition::Exists(true),
            DocumentPrecondition::UpdateTime,
        );
        let write = TxWrite {
            doc_path: path,
            op: CommitOp::Upsert {
                fields,
                update_mask: Some(vec![
                    "status".to_owned(),
                    "dismiss_reason".to_owned(),
                    "resolved_at".to_owned(),
                    "resolved_by".to_owned(),
                    "version".to_owned(),
                    "updated_at".to_owned(),
                ]),
            },
            precondition: Some(precondition),
            update_transforms: Vec::new(),
        };
        self.client
            .commit_tx_writes(&[write], None)
            .await
            .map_err(map_precondition_err)?;
        Ok(proposal)
    }

    async fn mark_escalated(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        conversation_id: &ConversationId,
        now: DateTime<Utc>,
    ) -> Result<Proposal, ProposalsError> {
        let path = format!("users/{uid}/proposals/{proposal_id}");
        let meta = self
            .client
            .get_document_with_meta(&path)
            .await?
            .ok_or_else(|| ProposalsError::NotFound("Proposal not found.".to_owned()))?;
        let (mut proposal, _) = decode_proposal_with_meta(&meta.document)?;
        logic::ensure_can_escalate(&proposal)?;

        proposal.status = ProposalStatus::Escalated;
        proposal.conversation_id = Some(conversation_id.clone());
        proposal.version = proposal.version.saturating_add(1);
        proposal.updated_at = now;

        let mut fields = BTreeMap::new();
        fields.insert("status".to_owned(), FsValue::String("escalated".to_owned()));
        fields.insert(
            "conversation_id".to_owned(),
            FsValue::String(conversation_id.as_str().to_owned()),
        );
        fields.insert("version".to_owned(), FsValue::Integer(proposal.version));
        fields.insert("updated_at".to_owned(), FsValue::Timestamp(now));

        let precondition = meta.update_time.map_or(
            DocumentPrecondition::Exists(true),
            DocumentPrecondition::UpdateTime,
        );
        let write = TxWrite {
            doc_path: path,
            op: CommitOp::Upsert {
                fields,
                update_mask: Some(vec![
                    "status".to_owned(),
                    "conversation_id".to_owned(),
                    "version".to_owned(),
                    "updated_at".to_owned(),
                ]),
            },
            precondition: Some(precondition),
            update_transforms: Vec::new(),
        };
        self.client
            .commit_tx_writes(&[write], None)
            .await
            .map_err(map_precondition_err)?;
        Ok(proposal)
    }
}

fn map_precondition_err(err: FirestoreError) -> ProposalsError {
    match err {
        FirestoreError::Http {
            status: Some(409 | 412),
            ..
        } => ProposalsError::Conflict("proposal was modified concurrently".to_owned()),
        other => ProposalsError::Storage(other),
    }
}

fn collect_validated_target_paths(
    uid: &UserId,
    diffs: &[ProposalDiff],
) -> Result<Vec<String>, ProposalsError> {
    let plans_prefix = format!("users/{uid}/plans/");
    let workouts_prefix = format!("users/{uid}/workouts/");
    let mut paths = BTreeSet::new();
    for diff in diffs {
        let plan_path = format!("{plans_prefix}{}", diff.plan_id);
        if !plan_path.starts_with(&plans_prefix) {
            return Err(ProposalsError::validation(
                "diffs.plan_id",
                "disallowed_path",
                "target plan path violates tenant allowlist",
            ));
        }
        paths.insert(plan_path);
        if let Some(sid) = &diff.session_id {
            let workout_path = format!("{workouts_prefix}{sid}");
            if !workout_path.starts_with(&workouts_prefix) {
                return Err(ProposalsError::validation(
                    "diffs.session_id",
                    "disallowed_path",
                    "target workout path violates tenant allowlist",
                ));
            }
            paths.insert(workout_path);
        }
    }
    Ok(paths.into_iter().collect())
}

struct DiffTxAccumulator<'a> {
    uid: &'a UserId,
    proposal_id: &'a ProposalId,
    now: DateTime<Utc>,
    docs_by_path: &'a BTreeMap<String, FirestoreDocMeta>,
    writes: Vec<TxWrite>,
    touched_plans: BTreeSet<PlanId>,
    touched_sessions: BTreeSet<WorkoutId>,
}

impl DiffTxAccumulator<'_> {
    fn apply_diff(&mut self, diff: &ProposalDiff) -> Result<(), ProposalsError> {
        let plan_path = format!("users/{}/plans/{}", self.uid, diff.plan_id);
        match diff.operation {
            ProposalDiffOp::AddSession => {
                let plan_meta = self
                    .docs_by_path
                    .get(&plan_path)
                    .ok_or_else(|| ProposalsError::NotFound("Target plan not found.".to_owned()))?;
                let plan = decode_plan(&plan_meta.document)?;
                let workout = build_new_workout_from_diff(&plan, diff, self.proposal_id, self.now)?;
                self.touched_plans.insert(plan.id);
                self.touched_sessions.insert(workout.id.clone());
                self.writes.push(TxWrite {
                    doc_path: format!("users/{}/workouts/{}", self.uid, workout.id),
                    op: CommitOp::Upsert {
                        fields: encode_workout(&workout, None),
                        update_mask: None,
                    },
                    precondition: Some(DocumentPrecondition::Exists(false)),
                    update_transforms: Vec::new(),
                });
            }
            ProposalDiffOp::ScaleLoad => {
                let plan_meta = self
                    .docs_by_path
                    .get(&plan_path)
                    .ok_or_else(|| ProposalsError::NotFound("Target plan not found.".to_owned()))?;
                let mut plan = decode_plan(&plan_meta.document)?;
                apply_diff_to_plan(&mut plan, diff, self.now)?;
                self.touched_plans.insert(plan.id.clone());
                self.writes.push(TxWrite {
                    doc_path: plan_path,
                    op: CommitOp::Upsert {
                        fields: encode_plan(&plan, None),
                        update_mask: Some(vec!["goal_metrics".to_owned(), "updated_at".to_owned()]),
                    },
                    precondition: plan_meta
                        .update_time
                        .clone()
                        .map(DocumentPrecondition::UpdateTime),
                    update_transforms: Vec::new(),
                });
                if let Some(sid) = &diff.session_id {
                    self.stage_workout_diff(sid, diff)?;
                }
            }
            ProposalDiffOp::ModifySession
            | ProposalDiffOp::MoveSession
            | ProposalDiffOp::SkipSession => {
                let sid = diff.session_id.as_ref().ok_or_else(|| {
                    ProposalsError::validation(
                        "diffs.session_id",
                        "required",
                        "session_id is required for session diff",
                    )
                })?;
                self.touched_plans.insert(diff.plan_id.clone());
                self.stage_workout_diff(sid, diff)?;
            }
        }
        Ok(())
    }

    fn stage_workout_diff(
        &mut self,
        session_id: &WorkoutId,
        diff: &ProposalDiff,
    ) -> Result<(), ProposalsError> {
        let w_path = format!("users/{}/workouts/{session_id}", self.uid);
        let w_meta = self
            .docs_by_path
            .get(&w_path)
            .ok_or_else(|| ProposalsError::NotFound("Target session not found.".to_owned()))?;
        let mut workout = decode_workout(&w_meta.document)?;
        let snapshot = FsValue::Map(encode_workout(&workout, None));
        apply_diff_to_workout(&mut workout, diff, self.proposal_id, self.now)?;
        self.touched_sessions.insert(workout.id.clone());
        self.writes.push(TxWrite {
            doc_path: w_path,
            op: CommitOp::Upsert {
                fields: encode_workout(&workout, Some(snapshot)),
                update_mask: None,
            },
            precondition: w_meta
                .update_time
                .clone()
                .map(DocumentPrecondition::UpdateTime),
            update_transforms: Vec::new(),
        });
        Ok(())
    }
}

fn build_proposal_status_write(
    prop_path: &str,
    prop_meta: &FirestoreDocMeta,
    proposal: &Proposal,
    uid: &UserId,
    idempotency_key: Option<&str>,
) -> TxWrite {
    let mut fields = BTreeMap::new();
    fields.insert("status".to_owned(), FsValue::String("accepted".to_owned()));
    fields.insert(
        "accepted_request_id".to_owned(),
        idempotency_key.map_or(FsValue::Null, |k| FsValue::String(k.to_owned())),
    );
    fields.insert(
        "decision_note".to_owned(),
        proposal
            .decision_note
            .as_ref()
            .map_or(FsValue::Null, |n| FsValue::String(n.clone())),
    );
    fields.insert(
        "resolved_at".to_owned(),
        proposal
            .decided_at
            .map_or(FsValue::Null, FsValue::Timestamp),
    );
    fields.insert(
        "resolved_by".to_owned(),
        FsValue::String(uid.as_str().to_owned()),
    );
    fields.insert("version".to_owned(), FsValue::Integer(proposal.version));
    fields.insert(
        "updated_at".to_owned(),
        FsValue::Timestamp(proposal.updated_at),
    );

    let precondition = prop_meta.update_time.clone().map_or(
        DocumentPrecondition::Exists(true),
        DocumentPrecondition::UpdateTime,
    );
    TxWrite {
        doc_path: prop_path.to_owned(),
        op: CommitOp::Upsert {
            fields,
            update_mask: Some(vec![
                "status".to_owned(),
                "accepted_request_id".to_owned(),
                "decision_note".to_owned(),
                "resolved_at".to_owned(),
                "resolved_by".to_owned(),
                "version".to_owned(),
                "updated_at".to_owned(),
            ]),
        },
        precondition: Some(precondition),
        update_transforms: Vec::new(),
    }
}

/// Encodes a [`Proposal`] into Firestore document fields matching `db_contracts.md` §2.11.
#[must_use]
pub fn encode_proposal(
    p: &Proposal,
    accepted_request_id: Option<&str>,
    resolved_by: Option<&str>,
) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String(p.id.as_str().to_owned()));
    f.insert(
        "status".to_owned(),
        FsValue::String(enum_to_wire(&p.status)),
    );
    f.insert(
        "trigger_type".to_owned(),
        FsValue::String(enum_to_wire(&p.trigger)),
    );
    f.insert(
        "sync_job_id".to_owned(),
        p.sync_job_id
            .as_ref()
            .map_or(FsValue::Null, |id| FsValue::String(id.as_str().to_owned())),
    );
    f.insert(
        "life_event_id".to_owned(),
        p.life_event_id
            .as_ref()
            .map_or(FsValue::Null, |id| FsValue::String(id.as_str().to_owned())),
    );
    f.insert(
        "conversation_id".to_owned(),
        p.conversation_id
            .as_ref()
            .map_or(FsValue::Null, |id| FsValue::String(id.as_str().to_owned())),
    );
    f.insert("headline".to_owned(), FsValue::String(p.title.clone()));
    f.insert(
        "situational_brief".to_owned(),
        FsValue::String(p.situational_brief.clone()),
    );
    f.insert("rationale".to_owned(), FsValue::String(p.rationale.clone()));
    f.insert(
        "affected_plan_ids".to_owned(),
        FsValue::Array(
            p.affected_plan_ids
                .iter()
                .map(|id| FsValue::String(id.as_str().to_owned()))
                .collect(),
        ),
    );
    f.insert("jev_triage".to_owned(), encode_jev_triage(p));
    f.insert(
        "diff_ops".to_owned(),
        FsValue::Array(p.diffs.iter().map(encode_diff).collect()),
    );
    f.insert(
        "idempotency_token".to_owned(),
        FsValue::String(p.idempotency_token.clone()),
    );
    f.insert(
        "accepted_request_id".to_owned(),
        accepted_request_id.map_or(FsValue::Null, |k| FsValue::String(k.to_owned())),
    );
    f.insert(
        "decision_note".to_owned(),
        p.decision_note
            .as_ref()
            .map_or(FsValue::Null, |n| FsValue::String(n.clone())),
    );
    f.insert(
        "resolved_at".to_owned(),
        p.decided_at.map_or(FsValue::Null, FsValue::Timestamp),
    );
    f.insert(
        "resolved_by".to_owned(),
        resolved_by.map_or(FsValue::Null, |r| FsValue::String(r.to_owned())),
    );
    f.insert("expires_at".to_owned(), FsValue::Timestamp(p.expires_at));
    f.insert("version".to_owned(), FsValue::Integer(p.version));
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(p.created_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(p.updated_at));
    f
}

fn encode_jev_triage(p: &Proposal) -> FsValue {
    let mut triage = BTreeMap::new();
    triage.insert(
        "source".to_owned(),
        FsValue::String(enum_to_wire(&p.decision_layer)),
    );
    triage.insert(
        "action_choice".to_owned(),
        FsValue::String(enum_to_wire(&p.recommended_action)),
    );
    triage.insert(
        "choice_confidence".to_owned(),
        FsValue::Double(finite_unit(p.confidence)),
    );
    let mut risks = BTreeMap::new();
    risks.insert(
        "overtraining_risk".to_owned(),
        FsValue::Double(finite_unit(p.overtraining_risk)),
    );
    risks.insert(
        "missed_key_session".to_owned(),
        FsValue::Double(finite_unit(p.missed_key_session)),
    );
    risks.insert(
        "schedule_conflict".to_owned(),
        FsValue::Double(finite_unit(p.schedule_conflict)),
    );
    triage.insert("risk_nouls".to_owned(), FsValue::Map(risks));
    FsValue::Map(triage)
}

fn encode_diff(d: &ProposalDiff) -> FsValue {
    let mut m = BTreeMap::new();
    m.insert("diff_id".to_owned(), FsValue::String(d.diff_id.clone()));
    m.insert("op".to_owned(), FsValue::String(enum_to_wire(&d.operation)));
    m.insert(
        "plan_id".to_owned(),
        FsValue::String(d.plan_id.as_str().to_owned()),
    );
    m.insert(
        "plan_priority".to_owned(),
        FsValue::String(enum_to_wire(&d.plan_priority)),
    );
    m.insert(
        "session_id".to_owned(),
        d.session_id
            .as_ref()
            .map_or(FsValue::Null, |id| FsValue::String(id.as_str().to_owned())),
    );
    m.insert(
        "before".to_owned(),
        d.before
            .as_ref()
            .map_or(FsValue::Null, |s| FsValue::String(s.clone())),
    );
    m.insert(
        "after".to_owned(),
        d.after
            .as_ref()
            .map_or(FsValue::Null, |s| FsValue::String(s.clone())),
    );
    m.insert("summary".to_owned(), FsValue::String(d.summary.clone()));
    FsValue::Map(m)
}

/// Decodes a [`Proposal`] and its `accepted_request_id` metadata from a Firestore document.
///
/// # Errors
/// Returns [`ProposalsError::Internal`] if required identifiers are missing or invalid.
pub fn decode_proposal_with_meta(
    doc: &FirestoreDocument,
) -> Result<(Proposal, Option<String>), ProposalsError> {
    let f = &doc.fields;
    let id = ProposalId::new(
        field_str(f, "id")
            .ok_or_else(|| ProposalsError::Internal(anyhow::anyhow!("proposal missing id")))?,
    )
    .map_err(|e| ProposalsError::Internal(anyhow::anyhow!("invalid proposal id: {e}")))?;
    let now = Utc::now();
    let triage = f.get("jev_triage").and_then(FsValue::as_map);
    let risks = triage
        .and_then(|t| t.get("risk_nouls"))
        .and_then(FsValue::as_map);

    let diffs = decode_diffs(f)?;
    let affected_plan_ids = f
        .get("affected_plan_ids")
        .and_then(FsValue::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(FsValue::as_str)
                .filter_map(|s| PlanId::new(s).ok())
                .collect()
        })
        .unwrap_or_default();

    let accepted_request_id = field_str(f, "accepted_request_id").map(str::to_owned);
    let decision_note = field_str(f, "decision_note")
        .or_else(|| field_str(f, "dismiss_reason"))
        .map(str::to_owned);

    let proposal = Proposal {
        id,
        status: field_str(f, "status")
            .and_then(from_wire::<ProposalStatus>)
            .unwrap_or(ProposalStatus::Pending),
        trigger: field_str(f, "trigger_type")
            .and_then(from_wire::<ProposalTrigger>)
            .unwrap_or(ProposalTrigger::Sync),
        decision_layer: triage
            .and_then(|t| field_str(t, "source"))
            .and_then(from_wire::<DecisionLayer>)
            .unwrap_or(DecisionLayer::Deterministic),
        recommended_action: triage
            .and_then(|t| field_str(t, "action_choice"))
            .and_then(from_wire::<RecommendedAction>)
            .unwrap_or(RecommendedAction::KeepPlan),
        title: field_str(f, "headline").unwrap_or_default().to_owned(),
        situational_brief: field_str(f, "situational_brief")
            .unwrap_or_default()
            .to_owned(),
        rationale: field_str(f, "rationale").unwrap_or_default().to_owned(),
        overtraining_risk: risks
            .and_then(|r| r.get("overtraining_risk"))
            .and_then(FsValue::as_f64)
            .unwrap_or(0.0),
        missed_key_session: risks
            .and_then(|r| r.get("missed_key_session"))
            .and_then(FsValue::as_f64)
            .unwrap_or(0.0),
        schedule_conflict: risks
            .and_then(|r| r.get("schedule_conflict"))
            .and_then(FsValue::as_f64)
            .unwrap_or(0.0),
        confidence: triage
            .and_then(|t| t.get("choice_confidence"))
            .and_then(FsValue::as_f64)
            .unwrap_or(0.5),
        affected_plan_ids,
        diffs,
        sync_job_id: field_str(f, "sync_job_id").and_then(|s| SyncJobId::new(s).ok()),
        life_event_id: field_str(f, "life_event_id").and_then(|s| LifeEventId::new(s).ok()),
        conversation_id: field_str(f, "conversation_id").and_then(|s| ConversationId::new(s).ok()),
        idempotency_token: field_str(f, "idempotency_token")
            .unwrap_or_default()
            .to_owned(),
        decision_note,
        decided_at: field_ts(f, "resolved_at"),
        expires_at: field_ts(f, "expires_at").unwrap_or(now),
        version: f.get("version").and_then(FsValue::as_i64).unwrap_or(1),
        created_at: field_ts(f, "created_at").unwrap_or(now),
        updated_at: field_ts(f, "updated_at").unwrap_or(now),
    };
    Ok((proposal, accepted_request_id))
}

fn decode_diffs(f: &BTreeMap<String, FsValue>) -> Result<Vec<ProposalDiff>, ProposalsError> {
    let Some(arr) = f.get("diff_ops").and_then(FsValue::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(m) = item.as_map() else {
            continue;
        };
        let plan_id_raw = field_str(m, "plan_id").ok_or_else(|| {
            ProposalsError::Internal(anyhow::anyhow!("proposal diff missing plan_id"))
        })?;
        let plan_id = PlanId::new(plan_id_raw)
            .map_err(|e| ProposalsError::Internal(anyhow::anyhow!("invalid diff plan_id: {e}")))?;
        let operation = field_str(m, "op")
            .and_then(from_wire::<ProposalDiffOp>)
            .ok_or_else(|| ProposalsError::Internal(anyhow::anyhow!("invalid diff operation")))?;
        out.push(ProposalDiff {
            diff_id: field_str(m, "diff_id").unwrap_or_default().to_owned(),
            operation,
            plan_id,
            plan_priority: field_str(m, "plan_priority")
                .and_then(from_wire::<PlanPriority>)
                .unwrap_or(PlanPriority::Supporting),
            session_id: field_str(m, "session_id").and_then(|s| WorkoutId::new(s).ok()),
            before: field_str(m, "before").map(str::to_owned),
            after: field_str(m, "after").map(str::to_owned),
            summary: field_str(m, "summary").unwrap_or_default().to_owned(),
        });
    }
    Ok(out)
}

fn finite_unit(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn field_str<'a>(map: &'a BTreeMap<String, FsValue>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(FsValue::as_str)
}

fn field_ts(map: &BTreeMap<String, FsValue>, key: &str) -> Option<DateTime<Utc>> {
    map.get(key).and_then(FsValue::as_timestamp)
}

fn from_wire<T: serde::de::DeserializeOwned>(raw: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(raw.to_owned())).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firestore::StaticTokenProvider;
    use axum::http::StatusCode;
    use axum::response::IntoResponse as _;
    use axum::routing::post;
    use axum::{Json, Router};
    use chrono::TimeZone;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;

    #[test]
    fn test_proposal_firestore_codec_roundtrip() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 10, 3).unwrap();
        let proposal = Proposal {
            id: ProposalId::new("prop-001").unwrap(),
            status: ProposalStatus::Accepted,
            trigger: ProposalTrigger::Sync,
            decision_layer: DecisionLayer::Jev,
            recommended_action: RecommendedAction::DowngradeToday,
            title: "Swap to Easy Z2".to_owned(),
            situational_brief: "HRV down".to_owned(),
            rationale: "Protect HM".to_owned(),
            overtraining_risk: 0.78,
            missed_key_session: 0.12,
            schedule_conflict: 0.22,
            confidence: 0.86,
            affected_plan_ids: vec![PlanId::new("plan-1").unwrap()],
            diffs: vec![ProposalDiff {
                diff_id: "diff-1".to_owned(),
                operation: ProposalDiffOp::SkipSession,
                plan_id: PlanId::new("plan-1").unwrap(),
                plan_priority: PlanPriority::Supporting,
                session_id: Some(WorkoutId::new("sess-1").unwrap()),
                before: None,
                after: None,
                summary: "Skip".to_owned(),
            }],
            sync_job_id: Some(SyncJobId::new("job-1").unwrap()),
            life_event_id: None,
            conversation_id: None,
            idempotency_token: "tok-1".to_owned(),
            decision_note: Some("ok".to_owned()),
            decided_at: Some(now),
            expires_at: now + chrono::Duration::hours(24),
            version: 2,
            created_at: now,
            updated_at: now,
        };
        let doc = FirestoreDocument {
            name: "p".to_owned(),
            fields: encode_proposal(&proposal, Some("idem-key-1"), Some("u1")),
        };
        let (decoded, req_id) = decode_proposal_with_meta(&doc).unwrap();
        assert_eq!(decoded, proposal);
        assert_eq!(req_id.as_deref(), Some("idem-key-1"));
    }

    async fn spawn_contention_mock_server(
        prop: &Proposal,
    ) -> (
        std::net::SocketAddr,
        Arc<AtomicUsize>,
        Arc<AtomicUsize>,
        tokio::task::JoinHandle<()>,
    ) {
        let mut raw_fields = serde_json::Map::new();
        for (k, v) in encode_proposal(prop, None, None) {
            raw_fields.insert(k, v.to_json().unwrap());
        }
        let raw_fields = Arc::new(serde_json::Value::Object(raw_fields));
        let commit_calls = Arc::new(AtomicUsize::new(0));
        let rollback_calls = Arc::new(AtomicUsize::new(0));
        let cc = Arc::clone(&commit_calls);
        let rc = Arc::clone(&rollback_calls);

        let app = Router::new()
            .route(
                "/v1/projects/test-proj/databases/(default)/documents:beginTransaction",
                post(|| async { Json(json!({ "transaction": "tx-tok" })) }),
            )
            .route(
                "/v1/projects/test-proj/databases/(default)/documents:batchGet",
                post(move || {
                    let fields = Arc::clone(&raw_fields);
                    async move {
                        Json(json!([{
                            "found": {
                                "name": "projects/test-proj/databases/(default)/documents/users/u1/proposals/prop-1",
                                "updateTime": "2026-12-31T08:00:00Z",
                                "fields": *fields
                            }
                        }]))
                    }
                }),
            )
            .route(
                "/v1/projects/test-proj/databases/(default)/documents:commit",
                post(move || {
                    let cc = Arc::clone(&cc);
                    async move {
                        if cc.fetch_add(1, Ordering::SeqCst) == 0 {
                            (StatusCode::CONFLICT, Json(json!({}))).into_response()
                        } else {
                            (StatusCode::OK, Json(json!({ "writeResults": [] }))).into_response()
                        }
                    }
                }),
            )
            .route(
                "/v1/projects/test-proj/databases/(default)/documents:rollback",
                post(move || {
                    let rc = Arc::clone(&rc);
                    async move {
                        rc.fetch_add(1, Ordering::SeqCst);
                        Json(json!({}))
                    }
                }),
            );

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (addr, commit_calls, rollback_calls, server)
    }

    #[tokio::test]
    async fn test_firestore_accept_retries_on_409_contention_and_commits() {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let uid = UserId::new("u1").unwrap();
        let prop_id = ProposalId::new("prop-1").unwrap();
        let prop = Proposal {
            id: prop_id.clone(),
            status: ProposalStatus::Pending,
            trigger: ProposalTrigger::Manual,
            decision_layer: DecisionLayer::Deterministic,
            recommended_action: RecommendedAction::KeepPlan,
            title: "Test".to_owned(),
            situational_brief: "Brief".to_owned(),
            rationale: "Why".to_owned(),
            overtraining_risk: 0.2,
            missed_key_session: 0.1,
            schedule_conflict: 0.1,
            confidence: 0.9,
            affected_plan_ids: Vec::new(),
            diffs: Vec::new(),
            sync_job_id: None,
            life_event_id: None,
            conversation_id: None,
            idempotency_token: "t1".to_owned(),
            decision_note: None,
            decided_at: None,
            expires_at: now + chrono::Duration::hours(24),
            version: 1,
            created_at: now,
            updated_at: now,
        };
        let (addr, commit_calls, rollback_calls, server) =
            spawn_contention_mock_server(&prop).await;

        let client = Arc::new(
            FirestoreClient::new_with_base_url(
                "test-proj",
                format!("http://{addr}/v1/projects/test-proj/databases/(default)/documents"),
                Arc::new(StaticTokenProvider("owner".to_owned())),
            )
            .unwrap(),
        );
        let repo = FirestoreProposalsRepo::new(client);
        let res = repo
            .accept_proposal(
                &uid,
                &crate::features::proposals::repo::AcceptProposalParams {
                    proposal_id: &prop_id,
                    note: Some("ok".to_owned()),
                    idempotency_key: Some("idem-1".to_owned()),
                    now,
                },
            )
            .await
            .unwrap();
        assert_eq!(res.proposal.status, ProposalStatus::Accepted);
        assert_eq!(commit_calls.load(Ordering::SeqCst), 2);
        assert_eq!(rollback_calls.load(Ordering::SeqCst), 1);
        server.abort();
    }
}

#[cfg(test)]
#[path = "firestore_repo_test.rs"]
mod extra_tests;
