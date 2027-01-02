//! Repository and narrow integration port traits for the `coach` vertical slice.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use switchback_ai::{
    LlmProvider, MOCK_JEV_MODEL, MOCK_LLM_MODEL, MockLlmProvider, MockSystemOneClient,
    SystemOneClient,
};
use switchback_domain::{
    Clock, ConversationId, DecisionLayer, ProposalId, ProposalStatus, RecommendedAction, UserId,
};

use crate::features::coach::error::CoachError;
use crate::features::coach::logic;
use crate::features::coach::models::{
    AcceptProposalOutcome, AppendMessageInput, CoachUserContext, ConversationRecord,
    CreateProposalToolInput, MessageRecord, ProposalCardDto, ProposalDiffDto,
    ProposalRiskScoresDto, UsageDelta, enum_to_wire,
};

/// Paginated conversation query result returned by [`CoachRepo::list_conversations`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationPage {
    /// Ordered conversation summaries (`updated_at DESC`).
    pub items: Vec<ConversationRecord>,
    /// Opaque base64url cursor for the next page, if any.
    pub next_cursor: Option<String>,
    /// Whether additional records remain beyond this page.
    pub has_more: bool,
    /// Optional total conversation count when cheaply known (e.g., memory mode).
    pub total_count: Option<i64>,
}

/// Persistence abstraction for coach conversations, ordered messages, and monthly usage counters.
#[async_trait]
pub trait CoachRepo: Send + Sync {
    /// Lists non-archived conversations for `uid` ordered by `updated_at DESC`.
    ///
    /// # Errors
    /// Returns [`CoachError::Storage`] on persistence failure.
    async fn list_conversations(
        &self,
        uid: &UserId,
        limit: u32,
        cursor: Option<(DateTime<Utc>, String)>,
    ) -> Result<ConversationPage, CoachError>;

    /// Persists a newly created conversation document.
    ///
    /// # Errors
    /// Returns [`CoachError::Storage`] on persistence failure.
    async fn create_conversation(
        &self,
        uid: &UserId,
        conversation: &ConversationRecord,
    ) -> Result<(), CoachError>;

    /// Loads a non-archived conversation owned by `uid`, or `Ok(None)` if missing.
    ///
    /// # Errors
    /// Returns [`CoachError::Storage`] on persistence failure.
    async fn get_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
    ) -> Result<Option<ConversationRecord>, CoachError>;

    /// Updates a conversation's title and `updated_at`, returning `Ok(None)` if missing.
    ///
    /// # Errors
    /// Returns [`CoachError::Storage`] on persistence failure.
    async fn rename_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        title: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<Option<ConversationRecord>, CoachError>;

    /// Deletes a conversation and cascades all nested messages, returning `false` if missing.
    ///
    /// # Errors
    /// Returns [`CoachError::Storage`] on persistence failure or cascade bound overflow.
    async fn delete_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
    ) -> Result<bool, CoachError>;

    /// Lists messages within a conversation ordered by `created_at ASC, sequence ASC`.
    ///
    /// # Errors
    /// Returns [`CoachError::Storage`] on persistence failure.
    async fn list_messages(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        limit: usize,
    ) -> Result<Vec<MessageRecord>, CoachError>;

    /// Atomically appends a message assigning monotonic `sequence = last_sequence + 1`.
    ///
    /// Also updates parent `last_sequence`, `message_count`, `last_message_at`,
    /// `last_message_preview`, `last_intent`, token/cost totals, and `updated_at`.
    ///
    /// # Errors
    /// Returns [`CoachError::NotFound`] if the conversation does not exist for `uid`,
    /// or [`CoachError::Storage`] / [`CoachError::Conflict`] on transaction failures.
    async fn append_message(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        input: AppendMessageInput,
    ) -> Result<MessageRecord, CoachError>;

    /// Atomically increments monthly usage counters in `usage_monthly/{YYYY-MM}`.
    ///
    /// # Errors
    /// Returns [`CoachError::Validation`] if `month` is invalid or [`CoachError::Storage`] on error.
    async fn record_usage_delta(
        &self,
        uid: &UserId,
        month: &str,
        delta: &UsageDelta,
    ) -> Result<(), CoachError>;
}

/// Strictly `uid`-scoped tool port bridging `coach` to peer slices (`auth`, `readiness`,
/// `telemetry`, `plans`, `proposals`). Wired in `SC-BE-INT`.
#[async_trait]
pub trait CoachToolsPort: Send + Sync {
    /// Reads athlete coaching persona, sensitivity, timezone, provider preference, and context.
    ///
    /// # Errors
    /// Returns [`CoachError`] on dependency failure.
    async fn get_user_context(&self, uid: &UserId) -> Result<CoachUserContext, CoachError>;

    /// Reads the athlete's latest readiness overview (`get_readiness_summary`).
    ///
    /// # Errors
    /// Returns [`CoachError`] on dependency failure.
    async fn get_readiness_summary(
        &self,
        uid: &UserId,
        date: Option<&str>,
    ) -> Result<Value, CoachError>;

    /// Lists recent synced activities (`list_recent_activities`).
    ///
    /// # Errors
    /// Returns [`CoachError`] on dependency failure.
    async fn list_recent_activities(
        &self,
        uid: &UserId,
        limit: u32,
        sport: Option<&str>,
    ) -> Result<Value, CoachError>;

    /// Fetches a compact deterministic MoM/YoY/YTD training comparison rollup for the athlete.
    ///
    /// # Errors
    /// Returns [`CoachError`] on dependency failure.
    async fn get_training_comparisons(
        &self,
        uid: &UserId,
        as_of_date: Option<&str>,
        years: Option<u32>,
        sport: Option<&str>,
    ) -> Result<Value, CoachError>;

    /// Reads active or filtered parallel training plans (`get_active_plans`).
    ///
    /// # Errors
    /// Returns [`CoachError`] on dependency failure.
    async fn get_active_plans(
        &self,
        uid: &UserId,
        status: Option<&str>,
    ) -> Result<Value, CoachError>;

    /// Reads the merged multi-plan daily schedule (`get_unified_schedule`).
    ///
    /// # Errors
    /// Returns [`CoachError`] on dependency failure.
    async fn get_unified_schedule(
        &self,
        uid: &UserId,
        start_date: &str,
        end_date: &str,
    ) -> Result<Value, CoachError>;

    /// Persists a real pending proposal record (`propose_schedule_adjustment` / `propose_new_plan`).
    ///
    /// # Errors
    /// Returns [`CoachError`] on validation or persistence failure.
    async fn create_proposal(
        &self,
        uid: &UserId,
        input: CreateProposalToolInput,
    ) -> Result<ProposalCardDto, CoachError>;

    /// Accepts a proposal atomically via the peer proposals service.
    ///
    /// # Errors
    /// Returns [`CoachError::NotFound`] or [`CoachError::Conflict`] if invalid state.
    async fn accept_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        note: Option<String>,
    ) -> Result<AcceptProposalOutcome, CoachError>;

    /// Dismisses a proposal via the peer proposals service.
    ///
    /// # Errors
    /// Returns [`CoachError::NotFound`] or [`CoachError::Conflict`] if invalid state.
    async fn dismiss_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        reason: Option<String>,
    ) -> Result<ProposalCardDto, CoachError>;
}

/// Resolved Layer 2 and Layer 3 AI clients for a single athlete turn.
pub struct ResolvedCoachAi {
    /// Layer 2 System One client (`JevClient`, `LlmFallbackSystemOne`, or `MockSystemOneClient`).
    pub system_one: Arc<dyn SystemOneClient>,
    /// Model identifier passed to `system_one`.
    pub system_one_model: String,
    /// Fast Layer 3 LLM streaming provider for routine Q&A, telemetry, workout explanation, and form cues.
    pub chat_llm: Arc<dyn LlmProvider>,
    /// Optional explicit model override sent to `chat_llm`.
    pub chat_llm_model: Option<String>,
    /// High-reasoning Layer 3 LLM streaming provider for plan creation and schedule adjustments.
    pub planning_llm: Arc<dyn LlmProvider>,
    /// Optional explicit model override sent to `planning_llm`.
    pub planning_llm_model: Option<String>,
    /// Decision layer attribution reported on SSE `meta` and `done` frames.
    pub decision_layer: DecisionLayer,
}

impl ResolvedCoachAi {
    /// Selects the LLM provider and optional model override for the classified turn intent.
    #[must_use]
    pub fn select_llm(
        &self,
        intent: crate::features::coach::models::CoachIntentWire,
    ) -> (Arc<dyn LlmProvider>, Option<String>) {
        if logic::should_escalate_to_planning_llm(intent) {
            (
                Arc::clone(&self.planning_llm),
                self.planning_llm_model.clone(),
            )
        } else {
            (Arc::clone(&self.chat_llm), self.chat_llm_model.clone())
        }
    }
}

/// Resolves per-user AI adapters (live BYOK decryption in `SC-BE-INT`, deterministic mocks in dev/tests).
#[async_trait]
pub trait CoachAiResolver: Send + Sync {
    /// Constructs Layer 2 and Layer 3 clients scoped to `uid` without logging secret material.
    ///
    /// # Errors
    /// Returns [`CoachError`] if no valid provider is available or decryption fails.
    async fn resolve(
        &self,
        uid: &UserId,
        ctx: &CoachUserContext,
    ) -> Result<ResolvedCoachAi, CoachError>;
}

/// Deterministic mock [`CoachAiResolver`] used in `AI_MODE=mock` and unit tests.
#[derive(Clone, Default)]
pub struct MockCoachAiResolver {
    system_one: Option<Arc<dyn SystemOneClient>>,
    chat_llm: Option<Arc<dyn LlmProvider>>,
    planning_llm: Option<Arc<dyn LlmProvider>>,
}

impl MockCoachAiResolver {
    /// Creates a mock resolver backed by [`MockSystemOneClient`] and [`MockLlmProvider`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Overrides the Layer 2 and shared Layer 3 client (for deterministic unit test scenarios).
    #[must_use]
    pub fn with_clients(system_one: Arc<dyn SystemOneClient>, llm: Arc<dyn LlmProvider>) -> Self {
        Self {
            system_one: Some(system_one),
            chat_llm: Some(Arc::clone(&llm)),
            planning_llm: Some(llm),
        }
    }

    /// Overrides the Layer 2 client and distinct chat vs planning Layer 3 clients.
    #[must_use]
    pub fn with_role_clients(
        system_one: Arc<dyn SystemOneClient>,
        chat_llm: Arc<dyn LlmProvider>,
        planning_llm: Arc<dyn LlmProvider>,
    ) -> Self {
        Self {
            system_one: Some(system_one),
            chat_llm: Some(chat_llm),
            planning_llm: Some(planning_llm),
        }
    }
}

#[async_trait]
impl CoachAiResolver for MockCoachAiResolver {
    async fn resolve(
        &self,
        _uid: &UserId,
        _ctx: &CoachUserContext,
    ) -> Result<ResolvedCoachAi, CoachError> {
        let system_one = self
            .system_one
            .clone()
            .unwrap_or_else(|| Arc::new(MockSystemOneClient::new()));
        let default_llm: Option<Arc<dyn LlmProvider>> =
            if self.chat_llm.is_none() || self.planning_llm.is_none() {
                Some(Arc::new(MockLlmProvider::new()))
            } else {
                None
            };
        let chat_llm = self
            .chat_llm
            .clone()
            .or_else(|| default_llm.clone())
            .unwrap_or_else(|| Arc::new(MockLlmProvider::new()));
        let planning_llm = self
            .planning_llm
            .clone()
            .or(default_llm)
            .unwrap_or_else(|| Arc::new(MockLlmProvider::new()));
        let chat_llm_model = if self.chat_llm.is_some() {
            Some(chat_llm.default_model().to_owned())
        } else {
            Some(MOCK_LLM_MODEL.to_owned())
        };
        let planning_llm_model = if self.planning_llm.is_some() {
            Some(planning_llm.default_model().to_owned())
        } else {
            Some(MOCK_LLM_MODEL.to_owned())
        };
        let decision_layer = system_one.decision_layer();
        Ok(ResolvedCoachAi {
            system_one,
            system_one_model: MOCK_JEV_MODEL.to_owned(),
            chat_llm,
            chat_llm_model,
            planning_llm,
            planning_llm_model,
            decision_layer,
        })
    }
}

/// Thread-safe mock [`CoachToolsPort`] persisting per-user proposals in memory for dev/tests.
#[derive(Clone)]
pub struct MockCoachToolsPort {
    clock: Arc<dyn Clock>,
    proposals: Arc<RwLock<BTreeMap<(UserId, ProposalId), ProposalCardDto>>>,
    user_context: CoachUserContext,
}

impl MockCoachToolsPort {
    /// Creates a mock tools adapter returning realistic Switchback fixture data.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            proposals: Arc::new(RwLock::new(BTreeMap::new())),
            user_context: CoachUserContext {
                timezone: "America/Denver".to_owned(),
                readiness_summary: Some(
                    "Score 52 (caution), HRV -19.2% vs baseline, sleep 5.3h, ACWR 1.42".to_owned(),
                ),
                active_plans_summary: Some(
                    "Half Marathon 2027 (primary, date_bound); Base Strength (supporting, ongoing)"
                        .to_owned(),
                ),
                athlete_ctl: 58.4,
                athlete_atl: 82.9,
                prior_weekly_load: 320.0,
                ..CoachUserContext::default()
            },
        }
    }

    /// Overrides the mock athlete's `training_history_digest` context field for tests.
    #[must_use]
    pub fn with_training_history_digest(mut self, digest: Option<String>) -> Self {
        self.user_context.training_history_digest = digest;
        self
    }

    /// Returns a stored mock proposal for test assertions.
    ///
    /// # Errors
    /// Returns [`CoachError::Internal`] if the internal lock is poisoned.
    pub fn get_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
    ) -> Result<Option<ProposalCardDto>, CoachError> {
        let guard = self
            .proposals
            .read()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock tools lock poisoned")))?;
        Ok(guard.get(&(uid.clone(), proposal_id.clone())).cloned())
    }
}

#[async_trait]
impl CoachToolsPort for MockCoachToolsPort {
    async fn get_user_context(&self, _uid: &UserId) -> Result<CoachUserContext, CoachError> {
        Ok(self.user_context.clone())
    }

    async fn get_readiness_summary(
        &self,
        _uid: &UserId,
        _date: Option<&str>,
    ) -> Result<Value, CoachError> {
        Ok(json!({
            "summary": "Score 52 (caution), HRV -19.2%, ACWR 1.42",
            "readiness_score": 52,
            "hrv_delta_pct": -19.2,
            "acwr": 1.42,
            "sleep_hours": 5.3
        }))
    }

    async fn list_recent_activities(
        &self,
        _uid: &UserId,
        limit: u32,
        sport: Option<&str>,
    ) -> Result<Value, CoachError> {
        Ok(json!({
            "summary": format!("Listed up to {limit} recent activities"),
            "sport_filter": sport,
            "activities": []
        }))
    }

    async fn get_training_comparisons(
        &self,
        _uid: &UserId,
        as_of_date: Option<&str>,
        years: Option<u32>,
        sport: Option<&str>,
    ) -> Result<Value, CoachError> {
        let resolved_years = years.unwrap_or(3).clamp(1, 5);
        Ok(json!({
            "summary": format!("Training comparisons over {resolved_years} year(s)"),
            "as_of_date": as_of_date.unwrap_or("2027-01-02"),
            "years": resolved_years,
            "sport": sport,
            "mom": { "hours_delta_pct": 11.2, "tss": 182 },
            "ytd": { "hours_delta_pct": 11.2, "tss_delta_pct": 9.8 },
            "calendar_years": []
        }))
    }

    async fn get_active_plans(
        &self,
        _uid: &UserId,
        status: Option<&str>,
    ) -> Result<Value, CoachError> {
        Ok(json!({
            "summary": "2 active plans: Half Marathon (primary), Base Strength (supporting)",
            "status_filter": status.unwrap_or("active"),
            "plans": [
                { "plan_id": "plan-hm-2027", "title": "Half Marathon 2027", "priority": "primary", "kind": "date_bound" },
                { "plan_id": "plan-strength-ongoing", "title": "Base Strength", "priority": "supporting", "kind": "ongoing" }
            ]
        }))
    }

    async fn get_unified_schedule(
        &self,
        _uid: &UserId,
        start_date: &str,
        end_date: &str,
    ) -> Result<Value, CoachError> {
        Ok(json!({
            "summary": format!("Schedule {start_date}..{end_date}: 1 caution conflict"),
            "start_date": start_date,
            "end_date": end_date,
            "days": []
        }))
    }

    async fn create_proposal(
        &self,
        uid: &UserId,
        input: CreateProposalToolInput,
    ) -> Result<ProposalCardDto, CoachError> {
        let now = self.clock.now_utc();
        let id = ProposalId::generate();
        let affected_plan_ids: Vec<String> = input
            .diffs
            .iter()
            .map(|d| d.plan_id.as_str().to_owned())
            .collect();
        let diffs = input
            .diffs
            .iter()
            .enumerate()
            .map(|(idx, d)| ProposalDiffDto {
                diff_id: format!("diff-{}", idx + 1),
                operation: enum_to_wire(&d.operation),
                plan_id: d.plan_id.as_str().to_owned(),
                plan_priority: "primary".to_owned(),
                session_id: d.session_id.as_ref().map(|s| s.as_str().to_owned()),
                before: None,
                after: Some(json!({
                    "date": d.target_date,
                    "title": d.title,
                    "intensity": d.intensity,
                    "planned_duration_min": d.planned_duration_min,
                    "planned_load": d.planned_load,
                    "summary": d.summary
                })),
            })
            .collect();
        let severity = if matches!(input.recommended_action, RecommendedAction::SwapRest) {
            "critical"
        } else {
            "caution"
        };
        let card = ProposalCardDto {
            proposal_id: id.as_str().to_owned(),
            status: enum_to_wire(&ProposalStatus::Pending),
            trigger: "coach".to_owned(),
            severity: severity.to_owned(),
            title: input.title,
            situational_brief: input.situational_brief,
            rationale: input.rationale,
            recommended_action: enum_to_wire(&input.recommended_action),
            decision_layer: logic::decision_layer_str(input.decision_layer).to_owned(),
            risk_scores: ProposalRiskScoresDto {
                overtraining_risk: 0.65,
                missed_key_session: 0.15,
                schedule_conflict: 0.30,
                confidence: 0.82,
            },
            affected_plan_ids,
            diffs,
            escalated_conversation_id: Some(input.conversation_id.as_str().to_owned()),
            decision_note: None,
            decided_at: None,
            expires_at: now + chrono::Duration::hours(48),
            created_at: now,
            updated_at: now,
        };
        let mut guard = self
            .proposals
            .write()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock tools lock poisoned")))?;
        guard.insert((uid.clone(), id), card.clone());
        drop(guard);
        Ok(card)
    }

    async fn accept_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        note: Option<String>,
    ) -> Result<AcceptProposalOutcome, CoachError> {
        let now = self.clock.now_utc();
        let mut guard = self
            .proposals
            .write()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock tools lock poisoned")))?;
        let Some(proposal) = guard.get_mut(&(uid.clone(), proposal_id.clone())) else {
            return Err(CoachError::NotFound("Proposal not found.".to_owned()));
        };
        if !matches!(proposal.status.as_str(), "pending" | "escalated") {
            return Err(CoachError::Conflict(
                "Proposal has already been resolved.".to_owned(),
            ));
        }
        "accepted".clone_into(&mut proposal.status);
        proposal.decision_note = note;
        proposal.decided_at = Some(now);
        proposal.updated_at = now;
        let updated_plan_ids = proposal.affected_plan_ids.clone();
        let updated_session_ids = proposal
            .diffs
            .iter()
            .filter_map(|d| d.session_id.clone())
            .collect();
        let snapshot = proposal.clone();
        drop(guard);
        Ok(AcceptProposalOutcome {
            proposal: snapshot,
            updated_plan_ids,
            updated_session_ids,
        })
    }

    async fn dismiss_proposal(
        &self,
        uid: &UserId,
        proposal_id: &ProposalId,
        reason: Option<String>,
    ) -> Result<ProposalCardDto, CoachError> {
        let now = self.clock.now_utc();
        let mut guard = self
            .proposals
            .write()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock tools lock poisoned")))?;
        let Some(proposal) = guard.get_mut(&(uid.clone(), proposal_id.clone())) else {
            return Err(CoachError::NotFound("Proposal not found.".to_owned()));
        };
        if !matches!(proposal.status.as_str(), "pending" | "escalated") {
            return Err(CoachError::Conflict(
                "Proposal has already been resolved.".to_owned(),
            ));
        }
        "dismissed".clone_into(&mut proposal.status);
        proposal.decision_note = reason;
        proposal.decided_at = Some(now);
        proposal.updated_at = now;
        let snapshot = proposal.clone();
        drop(guard);
        Ok(snapshot)
    }
}
