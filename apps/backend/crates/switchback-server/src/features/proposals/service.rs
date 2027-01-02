//! Business orchestration service for the `proposals` vertical slice.

use std::sync::Arc;

use switchback_domain::{Clock, PlanId, Proposal, ProposalId, UserId};

use crate::features::proposals::error::ProposalsError;
use crate::features::proposals::logic;
use crate::features::proposals::models::{
    AcceptProposalResponse, EscalateProposalResponse, ListProposalsQuery, ProposalListResponse,
    ProposalResponse,
};
use crate::features::proposals::repo::{ProposalEscalationPort, ProposalsRepo};

/// Constructor-injected service handling proposal listing, accept, dismiss, and escalation.
pub struct ProposalsService {
    repo: Arc<dyn ProposalsRepo>,
    escalation: Arc<dyn ProposalEscalationPort>,
    clock: Arc<dyn Clock>,
}

impl ProposalsService {
    /// Constructs a new [`ProposalsService`] from injected dependencies.
    #[must_use]
    pub fn new(
        repo: Arc<dyn ProposalsRepo>,
        escalation: Arc<dyn ProposalEscalationPort>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            repo,
            escalation,
            clock,
        }
    }

    /// Creates and persists a new adaptive proposal (called by `sync`, `readiness`, `coach`).
    ///
    /// # Errors
    /// Returns [`ProposalsError`] if persistence fails.
    pub async fn create_proposal(
        &self,
        uid: &UserId,
        proposal: Proposal,
    ) -> Result<Proposal, ProposalsError> {
        self.repo.create_proposal(uid, &proposal).await?;
        Ok(proposal)
    }

    /// Lists paginated proposals matching optional `status` and `plan_id` filters.
    ///
    /// # Errors
    /// Returns [`ProposalsError`] on invalid query filters/cursor or storage failure.
    pub async fn list_proposals(
        &self,
        uid: &UserId,
        query: &ListProposalsQuery,
    ) -> Result<ProposalListResponse, ProposalsError> {
        let status = match query.status.as_deref() {
            Some(raw) => Some(logic::parse_proposal_status(raw)?),
            None => None,
        };
        let plan_id = match query.plan_id.as_deref() {
            Some(raw) => Some(PlanId::new(raw.trim()).map_err(|_| {
                ProposalsError::validation("plan_id", "invalid_id", "plan_id is invalid")
            })?),
            None => None,
        };
        let limit = logic::validate_page_limit(query.limit)?;
        let cursor = match query.cursor.as_deref() {
            Some(raw) => Some(logic::decode_cursor(raw)?),
            None => None,
        };
        let page = self
            .repo
            .list_proposals(
                uid,
                &crate::features::proposals::repo::ListProposalsParams {
                    status,
                    plan_id: plan_id.as_ref(),
                    limit,
                    cursor: cursor.as_ref(),
                },
            )
            .await?;
        Ok(ProposalListResponse {
            items: page.items.iter().map(ProposalResponse::from).collect(),
            next_cursor: page.next_cursor,
            has_more: page.has_more,
            total_count: page.total_count,
        })
    }

    /// Returns a single proposal owned by `uid`.
    ///
    /// # Errors
    /// Returns [`ProposalsError::NotFound`] or storage errors.
    pub async fn get_proposal(
        &self,
        uid: &UserId,
        raw_proposal_id: &str,
    ) -> Result<ProposalResponse, ProposalsError> {
        let id = parse_proposal_id(raw_proposal_id)?;
        let found = self
            .repo
            .get_proposal(uid, &id)
            .await?
            .ok_or_else(|| ProposalsError::NotFound("Proposal not found.".to_owned()))?;
        Ok(ProposalResponse::from(&found))
    }

    /// Atomically accepts a proposal and applies all allowlisted diffs.
    ///
    /// # Errors
    /// Returns [`ProposalsError::NotFound`], [`ProposalsError::Conflict`], or validation/storage errors.
    pub async fn accept_proposal(
        &self,
        uid: &UserId,
        raw_proposal_id: &str,
        note: Option<String>,
        idempotency_key: Option<String>,
    ) -> Result<AcceptProposalResponse, ProposalsError> {
        let id = parse_proposal_id(raw_proposal_id)?;
        let clean_note = logic::validate_optional_note("note", note)?;
        let clean_key = logic::validate_idempotency_key(idempotency_key.as_deref())?;
        let now = self.clock.now_utc();
        let res = self
            .repo
            .accept_proposal(
                uid,
                &crate::features::proposals::repo::AcceptProposalParams {
                    proposal_id: &id,
                    note: clean_note,
                    idempotency_key: clean_key,
                    now,
                },
            )
            .await?;
        Ok(AcceptProposalResponse {
            proposal: ProposalResponse::from(&res.proposal),
            updated_plan_ids: res
                .updated_plan_ids
                .into_iter()
                .map(|p| p.as_str().to_owned())
                .collect(),
            updated_session_ids: res
                .updated_session_ids
                .into_iter()
                .map(|s| s.as_str().to_owned())
                .collect(),
        })
    }

    /// Dismisses a `pending` or `escalated` proposal.
    ///
    /// # Errors
    /// Returns [`ProposalsError::NotFound`], [`ProposalsError::Conflict`], or validation/storage errors.
    pub async fn dismiss_proposal(
        &self,
        uid: &UserId,
        raw_proposal_id: &str,
        reason: Option<String>,
    ) -> Result<ProposalResponse, ProposalsError> {
        let id = parse_proposal_id(raw_proposal_id)?;
        let clean_reason = logic::validate_optional_note("reason", reason)?;
        let updated = self
            .repo
            .dismiss_proposal(uid, &id, clean_reason, self.clock.now_utc())
            .await?;
        Ok(ProposalResponse::from(&updated))
    }

    /// Escalates a `pending` or `escalated` proposal into a linked AI coach conversation.
    ///
    /// # Errors
    /// Returns [`ProposalsError::NotFound`], [`ProposalsError::Conflict`], or storage errors.
    pub async fn escalate_proposal(
        &self,
        uid: &UserId,
        raw_proposal_id: &str,
        message: Option<String>,
    ) -> Result<EscalateProposalResponse, ProposalsError> {
        let id = parse_proposal_id(raw_proposal_id)?;
        let clean_message = logic::validate_optional_note("message", message)?;
        let proposal = self
            .repo
            .get_proposal(uid, &id)
            .await?
            .ok_or_else(|| ProposalsError::NotFound("Proposal not found.".to_owned()))?;
        logic::ensure_can_escalate(&proposal)?;

        let conv_id = match &proposal.conversation_id {
            Some(existing) => existing.clone(),
            None => {
                self.escalation
                    .ensure_escalation_conversation(uid, &proposal, clean_message.as_deref())
                    .await?
            }
        };

        let updated = self
            .repo
            .mark_escalated(uid, &id, &conv_id, self.clock.now_utc())
            .await?;
        Ok(EscalateProposalResponse {
            proposal: ProposalResponse::from(&updated),
            conversation_id: conv_id.as_str().to_owned(),
        })
    }

    /// Counts proposals currently in `pending` state for `uid`.
    ///
    /// # Errors
    /// Returns [`ProposalsError::Storage`] on persistence failure.
    pub async fn count_pending(&self, uid: &UserId) -> Result<i64, ProposalsError> {
        self.repo.count_pending(uid).await
    }
}

fn parse_proposal_id(raw: &str) -> Result<ProposalId, ProposalsError> {
    ProposalId::new(raw).map_err(|_| ProposalsError::NotFound("Proposal not found.".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::plans::{MockPlansRepo, PlansRepo};
    use crate::features::proposals::mock_repo::MockProposalsRepo;
    use crate::features::proposals::repo::UuidEscalationPort;
    use chrono::{Duration, NaiveDate, TimeZone, Utc};
    use switchback_domain::{
        DecisionLayer, FixedClock, PlanKind, PlanPhase, PlanPriority, PlanStatus, PlannedWorkout,
        ProposalDiff, ProposalDiffOp, ProposalStatus, ProposalTrigger, RecommendedAction,
        SportCategory, TrainingPlan, WorkoutId, WorkoutIntensity, WorkoutStatus, WorkoutType,
    };

    async fn setup_fixture() -> (
        Arc<ProposalsService>,
        Arc<MockPlansRepo>,
        UserId,
        PlanId,
        WorkoutId,
        ProposalId,
    ) {
        let now = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let uid = UserId::new("athlete-1").unwrap();
        let plan_id = PlanId::new("plan-hm").unwrap();
        let session_id = WorkoutId::new("sess-045").unwrap();
        let prop_id = ProposalId::new("prop-001").unwrap();

        let plans_repo = Arc::new(MockPlansRepo::new());
        let plan = TrainingPlan {
            id: plan_id.clone(),
            title: "HM".to_owned(),
            description: String::new(),
            kind: PlanKind::DateBound,
            priority: PlanPriority::Primary,
            status: PlanStatus::Active,
            sports: vec![SportCategory::Running],
            start_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            target_date: Some(NaiveDate::from_ymd_opt(2027, 4, 18).unwrap()),
            goal_metric: None,
            weekly_target_hours: Some(6.0),
            weekly_target_load: Some(320.0),
            current_phase: PlanPhase::Build,
            progress_pct: 20.0,
            created_at: now,
            updated_at: now,
        };
        let workout = PlannedWorkout {
            id: session_id.clone(),
            plan_id: plan_id.clone(),
            plan_priority: PlanPriority::Primary,
            date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            sort_order: 0,
            title: "Threshold 3x10m".to_owned(),
            description: String::new(),
            sport_category: SportCategory::Running,
            workout_type: WorkoutType::Threshold,
            intensity: WorkoutIntensity::Threshold,
            status: WorkoutStatus::Scheduled,
            planned_duration_sec: 3_300,
            planned_distance_m: None,
            planned_tss: 62.0,
            matched_activity_id: None,
            actual_duration_sec: None,
            actual_tss: None,
            adherence_score: None,
            modified_by_proposal_id: None,
            created_at: now,
            updated_at: now,
        };
        plans_repo
            .create_plan_with_workouts(&uid, &plan, &[workout])
            .await
            .unwrap();

        let proposals_repo = Arc::new(MockProposalsRepo::new(plans_repo.clone()));
        let service = Arc::new(ProposalsService::new(
            proposals_repo,
            Arc::new(UuidEscalationPort),
            Arc::new(FixedClock::new(now)),
        ));
        let proposal = Proposal {
            id: prop_id.clone(),
            status: ProposalStatus::Pending,
            trigger: ProposalTrigger::Sync,
            decision_layer: DecisionLayer::Jev,
            recommended_action: RecommendedAction::DowngradeToday,
            title: "Downgrade threshold".to_owned(),
            situational_brief: "HRV down 19%".to_owned(),
            rationale: "Protect plan".to_owned(),
            overtraining_risk: 0.78,
            missed_key_session: 0.12,
            schedule_conflict: 0.22,
            confidence: 0.86,
            affected_plan_ids: vec![plan_id.clone()],
            diffs: vec![ProposalDiff {
                diff_id: "diff-1".to_owned(),
                operation: ProposalDiffOp::ModifySession,
                plan_id: plan_id.clone(),
                plan_priority: PlanPriority::Primary,
                session_id: Some(session_id.clone()),
                before: Some(r#"{"title":"Threshold 3x10m","planned_load":62.0}"#.to_owned()),
                after: Some(
                    r#"{"title":"Easy Zone 2","intensity":"easy","planned_duration_min":35,"planned_load":26.0}"#
                        .to_owned(),
                ),
                summary: "Swap threshold to easy Z2".to_owned(),
            }],
            sync_job_id: None,
            life_event_id: None,
            conversation_id: None,
            idempotency_token: "create-tok".to_owned(),
            decision_note: None,
            decided_at: None,
            expires_at: now + Duration::hours(24),
            version: 1,
            created_at: now,
            updated_at: now,
        };
        service.create_proposal(&uid, proposal).await.unwrap();
        (service, plans_repo, uid, plan_id, session_id, prop_id)
    }

    #[tokio::test]
    async fn test_concurrent_double_accept_yields_one_ok_one_conflict_and_idempotent_replay() {
        let (service, plans_repo, uid, _plan_id, session_id, prop_id) = setup_fixture().await;
        assert_eq!(service.count_pending(&uid).await.unwrap(), 1);

        let s1 = Arc::clone(&service);
        let s2 = Arc::clone(&service);
        let u1 = uid.clone();
        let u2 = uid.clone();
        let p1 = prop_id.as_str().to_owned();
        let p2 = prop_id.as_str().to_owned();

        let (r1, r2) = tokio::join!(
            tokio::spawn(async move {
                s1.accept_proposal(&u1, &p1, Some("yes".to_owned()), Some("idem-1".to_owned()))
                    .await
            }),
            tokio::spawn(async move {
                s2.accept_proposal(&u2, &p2, Some("yes".to_owned()), Some("idem-2".to_owned()))
                    .await
            })
        );
        let res1 = r1.unwrap();
        let res2 = r2.unwrap();
        let (ok_count, conflict_count) =
            [&res1, &res2]
                .into_iter()
                .fold((0, 0), |(ok, c), r| match r {
                    Ok(_) => (ok + 1, c),
                    Err(ProposalsError::Conflict(_)) => (ok, c + 1),
                    Err(other) => panic!("unexpected error: {other}"),
                });
        assert_eq!(ok_count, 1);
        assert_eq!(conflict_count, 1);

        let winning_key = if res1.is_ok() { "idem-1" } else { "idem-2" };
        // Matching Idempotency-Key replays cleanly as 200 OK with zero duplicate mutations.
        let replay = service
            .accept_proposal(&uid, prop_id.as_str(), None, Some(winning_key.to_owned()))
            .await
            .unwrap();
        assert_eq!(replay.proposal.status, "accepted");

        let updated_workout = plans_repo
            .get_workout(&uid, &session_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated_workout.title, "Easy Zone 2");
        assert_eq!(updated_workout.planned_duration_sec, 35 * 60);
        assert!((updated_workout.planned_tss - 26.0).abs() < 1e-6);
        assert_eq!(service.count_pending(&uid).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn test_escalate_reuse_conversation_and_dismiss_state_transitions() {
        let (service, _plans_repo, uid, _plan_id, _session_id, prop_id) = setup_fixture().await;
        let esc1 = service
            .escalate_proposal(&uid, prop_id.as_str(), Some("Why?".to_owned()))
            .await
            .unwrap();
        assert_eq!(esc1.proposal.status, "escalated");

        let esc2 = service
            .escalate_proposal(&uid, prop_id.as_str(), None)
            .await
            .unwrap();
        assert_eq!(esc1.conversation_id, esc2.conversation_id);

        let dismissed = service
            .dismiss_proposal(&uid, prop_id.as_str(), Some("Feel fresh".to_owned()))
            .await
            .unwrap();
        assert_eq!(dismissed.status, "dismissed");

        // Escalating or accepting after dismiss returns 409 Conflict.
        assert!(matches!(
            service
                .escalate_proposal(&uid, prop_id.as_str(), None)
                .await,
            Err(ProposalsError::Conflict(_))
        ));
        assert!(matches!(
            service
                .accept_proposal(&uid, prop_id.as_str(), None, Some("k".to_owned()))
                .await,
            Err(ProposalsError::Conflict(_))
        ));
    }
}
