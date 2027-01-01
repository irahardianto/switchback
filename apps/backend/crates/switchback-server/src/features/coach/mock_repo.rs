//! Thread-safe in-memory implementation of [`CoachRepo`] for local dev and unit tests.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use switchback_domain::{ConversationId, UserId};

use crate::features::coach::error::CoachError;
use crate::features::coach::logic;
use crate::features::coach::models::{
    AppendMessageInput, ConversationRecord, MessageRecord, UsageDelta,
};
use crate::features::coach::repo::{CoachRepo, ConversationPage};

/// Accumulated per-provider counter snapshot stored inside [`UsageMonthlySnapshot`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ProviderUsageSnapshot {
    /// Total requests routed to this provider.
    pub requests: i64,
    /// Cumulative input tokens.
    pub input_tokens: i64,
    /// Cumulative output tokens.
    pub output_tokens: i64,
    /// Cumulative estimated cost in micro-USD.
    pub cost_micro_usd: i64,
}

/// Accumulated monthly usage document matching `db_contracts.md` §2.14.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UsageMonthlySnapshot {
    /// Billing month (`YYYY-MM`).
    pub month: String,
    /// Layer 3 LLM request count.
    pub llm_requests: i64,
    /// Layer 3 LLM input tokens.
    pub llm_input_tokens: i64,
    /// Layer 3 LLM output tokens.
    pub llm_output_tokens: i64,
    /// Layer 3 LLM cost in micro-USD.
    pub llm_cost_micro_usd: i64,
    /// Layer 2 Jev request count.
    pub jev_requests: i64,
    /// Layer 2 Jev input tokens.
    pub jev_input_tokens: i64,
    /// Layer 2 Jev output tokens.
    pub jev_output_tokens: i64,
    /// Layer 2 Jev cost in micro-USD.
    pub jev_cost_micro_usd: i64,
    /// Per-provider usage totals keyed by allowlisted provider name.
    pub by_provider: BTreeMap<String, ProviderUsageSnapshot>,
    /// Manual sync counter.
    pub sync_manual_count: i64,
    /// Cron sync counter.
    pub sync_cron_count: i64,
    /// External provider request counter.
    pub sync_provider_requests: i64,
    /// FIT files parsed.
    pub fit_files_parsed: i64,
    /// Proposals generated.
    pub proposals_generated: i64,
}

#[derive(Default)]
struct MockCoachState {
    conversations: BTreeMap<(UserId, ConversationId), ConversationRecord>,
    messages: BTreeMap<(UserId, ConversationId), Vec<MessageRecord>>,
    usage_monthly: BTreeMap<(UserId, String), UsageMonthlySnapshot>,
}

/// In-memory [`CoachRepo`] adapter used when `STORAGE_MODE=memory` and in unit tests.
#[derive(Clone, Default)]
pub struct MockCoachRepo {
    state: Arc<RwLock<MockCoachState>>,
}

impl MockCoachRepo {
    /// Creates an empty [`MockCoachRepo`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads the accumulated monthly usage snapshot for `(uid, month)` in tests.
    ///
    /// # Errors
    /// Returns [`CoachError::Internal`] if the internal lock is poisoned.
    pub fn get_usage_monthly(
        &self,
        uid: &UserId,
        month: &str,
    ) -> Result<Option<UsageMonthlySnapshot>, CoachError> {
        let guard = self
            .state
            .read()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        Ok(guard
            .usage_monthly
            .get(&(uid.clone(), month.to_owned()))
            .cloned())
    }
}

#[async_trait]
impl CoachRepo for MockCoachRepo {
    async fn list_conversations(
        &self,
        uid: &UserId,
        limit: u32,
        cursor: Option<(DateTime<Utc>, String)>,
    ) -> Result<ConversationPage, CoachError> {
        let guard = self
            .state
            .read()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        let mut all: Vec<ConversationRecord> = guard
            .conversations
            .iter()
            .filter(|((owner, _), conv)| owner == uid && !conv.archived)
            .map(|(_, conv)| conv.clone())
            .collect();
        drop(guard);

        all.sort_by(|a, b| match b.updated_at.cmp(&a.updated_at) {
            Ordering::Equal => b.id.as_str().cmp(a.id.as_str()),
            other => other,
        });
        let total_count = i64::try_from(all.len()).ok();

        let filtered: Vec<ConversationRecord> = if let Some((cursor_ts, cursor_id)) = cursor {
            all.into_iter()
                .filter(|conv| {
                    conv.updated_at < cursor_ts
                        || (conv.updated_at == cursor_ts && conv.id.as_str() < cursor_id.as_str())
                })
                .collect()
        } else {
            all
        };

        let page_size = usize::try_from(limit).unwrap_or(20);
        let has_more = filtered.len() > page_size;
        let items: Vec<ConversationRecord> = filtered.into_iter().take(page_size).collect();
        let next_cursor = if has_more {
            items
                .last()
                .map(|last| logic::encode_conversation_cursor(last.updated_at, last.id.as_str()))
        } else {
            None
        };

        Ok(ConversationPage {
            items,
            next_cursor,
            has_more,
            total_count,
        })
    }

    async fn create_conversation(
        &self,
        uid: &UserId,
        conversation: &ConversationRecord,
    ) -> Result<(), CoachError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        let key = (uid.clone(), conversation.id.clone());
        guard
            .conversations
            .insert(key.clone(), conversation.clone());
        guard.messages.entry(key).or_default();
        Ok(())
    }

    async fn get_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
    ) -> Result<Option<ConversationRecord>, CoachError> {
        let guard = self
            .state
            .read()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        Ok(guard
            .conversations
            .get(&(uid.clone(), conversation_id.clone()))
            .filter(|conv| !conv.archived)
            .cloned())
    }

    async fn rename_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        title: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<Option<ConversationRecord>, CoachError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        let Some(conv) = guard
            .conversations
            .get_mut(&(uid.clone(), conversation_id.clone()))
            .filter(|c| !c.archived)
        else {
            return Ok(None);
        };
        title.clone_into(&mut conv.title);
        conv.updated_at = updated_at;
        Ok(Some(conv.clone()))
    }

    async fn delete_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
    ) -> Result<bool, CoachError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        let key = (uid.clone(), conversation_id.clone());
        let removed = guard.conversations.remove(&key).is_some();
        guard.messages.remove(&key);
        Ok(removed)
    }

    async fn list_messages(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        limit: usize,
    ) -> Result<Vec<MessageRecord>, CoachError> {
        let guard = self
            .state
            .read()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        let key = (uid.clone(), conversation_id.clone());
        if guard.conversations.get(&key).is_none_or(|c| c.archived) {
            return Ok(Vec::new());
        }
        let mut items = guard.messages.get(&key).cloned().unwrap_or_default();
        drop(guard);
        items.sort_by(|a, b| match a.created_at.cmp(&b.created_at) {
            Ordering::Equal => a.sequence.cmp(&b.sequence),
            other => other,
        });
        if limit > 0 && items.len() > limit {
            let start = items.len().saturating_sub(limit);
            items = items.split_off(start);
        }
        Ok(items)
    }

    async fn append_message(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        input: AppendMessageInput,
    ) -> Result<MessageRecord, CoachError> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        let key = (uid.clone(), conversation_id.clone());
        let Some(conv) = guard.conversations.get_mut(&key).filter(|c| !c.archived) else {
            return Err(CoachError::NotFound("Conversation not found.".to_owned()));
        };

        let next_sequence = conv.last_sequence.saturating_add(1);
        conv.last_sequence = next_sequence;
        conv.message_count = conv.message_count.saturating_add(1);
        conv.last_message_at = input.created_at;
        conv.updated_at = input.created_at;
        if let Some(ref intent) = input.intent {
            conv.last_intent = Some(intent.clone());
        }
        if let Some(preview) = input.last_message_preview.clone() {
            conv.last_message_preview = Some(preview);
        } else {
            conv.last_message_preview = Some(logic::build_message_preview(&input.content));
        }
        if let Some(usage) = input.usage {
            conv.total_input_tokens = conv.total_input_tokens.saturating_add(usage.input_tokens);
            conv.total_output_tokens = conv.total_output_tokens.saturating_add(usage.output_tokens);
            conv.total_cost_micro_usd = conv
                .total_cost_micro_usd
                .saturating_add(usage.estimated_cost_micro_usd);
        }

        let record = MessageRecord {
            id: input.id,
            conversation_id: conversation_id.clone(),
            sequence: next_sequence,
            role: input.role,
            content: logic::sanitize_stored_content(&input.content),
            intent: input.intent,
            provider: input.provider,
            model: input.model,
            decision_layer: input.decision_layer,
            tool_calls_summary: logic::bound_tool_summaries(input.tool_calls_summary),
            embedded_cards: logic::bound_embedded_cards(input.embedded_cards),
            usage: input.usage,
            correlation_id: input.correlation_id,
            created_at: input.created_at,
            updated_at: input.created_at,
        };
        guard.messages.entry(key).or_default().push(record.clone());
        Ok(record)
    }

    async fn record_usage_delta(
        &self,
        uid: &UserId,
        month: &str,
        delta: &UsageDelta,
    ) -> Result<(), CoachError> {
        logic::validate_month_key(month)?;
        let mut guard = self
            .state
            .write()
            .map_err(|_| CoachError::Internal(anyhow::anyhow!("mock coach lock poisoned")))?;
        let entry = guard
            .usage_monthly
            .entry((uid.clone(), month.to_owned()))
            .or_insert_with(|| UsageMonthlySnapshot {
                month: month.to_owned(),
                ..UsageMonthlySnapshot::default()
            });
        apply_usage_delta(entry, delta);
        Ok(())
    }
}

fn apply_usage_delta(entry: &mut UsageMonthlySnapshot, delta: &UsageDelta) {
    entry.llm_requests = entry.llm_requests.saturating_add(delta.llm_requests);
    entry.llm_input_tokens = entry
        .llm_input_tokens
        .saturating_add(delta.llm_input_tokens);
    entry.llm_output_tokens = entry
        .llm_output_tokens
        .saturating_add(delta.llm_output_tokens);
    entry.llm_cost_micro_usd = entry
        .llm_cost_micro_usd
        .saturating_add(delta.llm_cost_micro_usd);
    entry.jev_requests = entry.jev_requests.saturating_add(delta.jev_requests);
    entry.jev_input_tokens = entry
        .jev_input_tokens
        .saturating_add(delta.jev_input_tokens);
    entry.jev_output_tokens = entry
        .jev_output_tokens
        .saturating_add(delta.jev_output_tokens);
    entry.jev_cost_micro_usd = entry
        .jev_cost_micro_usd
        .saturating_add(delta.jev_cost_micro_usd);
    entry.sync_manual_count = entry
        .sync_manual_count
        .saturating_add(delta.sync_manual_count);
    entry.sync_cron_count = entry.sync_cron_count.saturating_add(delta.sync_cron_count);
    entry.sync_provider_requests = entry
        .sync_provider_requests
        .saturating_add(delta.sync_provider_requests);
    entry.fit_files_parsed = entry
        .fit_files_parsed
        .saturating_add(delta.fit_files_parsed);
    entry.proposals_generated = entry
        .proposals_generated
        .saturating_add(delta.proposals_generated);

    if let Some(raw_provider) = delta.provider.as_deref()
        && let Some(safe_key) = logic::sanitize_provider_key(raw_provider)
    {
        let prov = entry.by_provider.entry(safe_key.to_owned()).or_default();
        prov.requests = prov
            .requests
            .saturating_add(delta.llm_requests.saturating_add(delta.jev_requests));
        prov.input_tokens = prov.input_tokens.saturating_add(
            delta
                .llm_input_tokens
                .saturating_add(delta.jev_input_tokens),
        );
        prov.output_tokens = prov.output_tokens.saturating_add(
            delta
                .llm_output_tokens
                .saturating_add(delta.jev_output_tokens),
        );
        prov.cost_micro_usd = prov.cost_micro_usd.saturating_add(
            delta
                .llm_cost_micro_usd
                .saturating_add(delta.jev_cost_micro_usd),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use switchback_domain::{MessageId, MessageRole};

    fn sample_conv(id: &str, ts: DateTime<Utc>) -> ConversationRecord {
        ConversationRecord {
            id: ConversationId::new(id).unwrap(),
            title: format!("Thread {id}"),
            proposal_id: None,
            plan_id: None,
            archived: false,
            message_count: 0,
            last_sequence: 0,
            last_message_at: ts,
            last_intent: None,
            last_message_preview: None,
            active_plan_ids: Vec::new(),
            total_input_tokens: 0,
            total_output_tokens: 0,
            total_cost_micro_usd: 0,
            created_at: ts,
            updated_at: ts,
        }
    }

    #[tokio::test]
    async fn test_mock_coach_repo_isolates_tenants_assigns_sequence_and_cascades_delete() {
        let repo = MockCoachRepo::new();
        let u1 = UserId::new("u1").unwrap();
        let u2 = UserId::new("u2").unwrap();
        let ts = Utc.with_ymd_and_hms(2026, 12, 31, 8, 0, 0).unwrap();
        let cid = ConversationId::new("conv-1").unwrap();

        repo.create_conversation(&u1, &sample_conv("conv-1", ts))
            .await
            .unwrap();
        assert!(repo.get_conversation(&u2, &cid).await.unwrap().is_none());

        let m1 = repo
            .append_message(
                &u1,
                &cid,
                AppendMessageInput {
                    id: MessageId::new("m1").unwrap(),
                    role: MessageRole::User,
                    content: "Hello coach".to_owned(),
                    intent: None,
                    provider: None,
                    model: None,
                    decision_layer: None,
                    tool_calls_summary: Vec::new(),
                    embedded_cards: Vec::new(),
                    usage: None,
                    correlation_id: "cid-1".to_owned(),
                    created_at: ts,
                    last_message_preview: None,
                },
            )
            .await
            .unwrap();
        let m2 = repo
            .append_message(
                &u1,
                &cid,
                AppendMessageInput {
                    id: MessageId::new("m2").unwrap(),
                    role: MessageRole::Assistant,
                    content: "Hi athlete".to_owned(),
                    intent: Some("general_qa".to_owned()),
                    provider: Some("mock".to_owned()),
                    model: Some("mock-coach-v1".to_owned()),
                    decision_layer: Some("mock".to_owned()),
                    tool_calls_summary: Vec::new(),
                    embedded_cards: Vec::new(),
                    usage: None,
                    correlation_id: "cid-1".to_owned(),
                    created_at: ts + chrono::Duration::seconds(1),
                    last_message_preview: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(m1.sequence, 1);
        assert_eq!(m2.sequence, 2);

        let msgs = repo.list_messages(&u1, &cid, 10).await.unwrap();
        assert_eq!(msgs.len(), 2);
        assert!(repo.delete_conversation(&u1, &cid).await.unwrap());
        assert!(repo.list_messages(&u1, &cid, 10).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_mock_coach_repo_accumulates_usage_monthly_micro_usd() {
        let repo = MockCoachRepo::new();
        let u1 = UserId::new("u1").unwrap();
        repo.record_usage_delta(
            &u1,
            "2026-12",
            &UsageDelta::for_llm("gemini", 1, 500, 200, 650),
        )
        .await
        .unwrap();
        repo.record_usage_delta(
            &u1,
            "2026-12",
            &UsageDelta::for_llm("gemini", 1, 100, 50, 155),
        )
        .await
        .unwrap();
        repo.record_usage_delta(&u1, "2026-12", &UsageDelta::for_jev(1, 200, 40, 32))
            .await
            .unwrap();

        let snap = repo.get_usage_monthly(&u1, "2026-12").unwrap().unwrap();
        assert_eq!(snap.llm_requests, 2);
        assert_eq!(snap.llm_cost_micro_usd, 805);
        assert_eq!(snap.jev_requests, 1);
        assert_eq!(snap.jev_cost_micro_usd, 32);
        assert_eq!(snap.by_provider["gemini"].cost_micro_usd, 805);
        assert_eq!(snap.by_provider["typesafe_jev"].cost_micro_usd, 32);
    }
}
