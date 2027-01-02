//! Cloud Firestore v1 REST implementation of [`CoachRepo`].
//!
//! Enforces monotonic `sequence` assignment inside a `readWrite` transaction with
//! `currentDocument.updateTime` preconditions (`db_contracts.md` §6.8), bounded
//! cascade delete, and atomic integer `usage_monthly` increments (`db_contracts.md` §6.6).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::json;
use switchback_ai::is_safe_youtube_search_url;
use switchback_domain::{ConversationId, MessageId, MessageRole, PlanId, ProposalId, UserId};

use crate::features::coach::error::CoachError;
use crate::features::coach::logic;
use crate::features::coach::models::{
    AppendMessageInput, ConversationRecord, MessageRecord, StoredEmbeddedCard, StoredMessageUsage,
    StoredToolCallSummary, UsageDelta,
};
use crate::features::coach::repo::{CoachRepo, ConversationPage};
use crate::firestore::{
    CommitOp, CommitWrite, DocumentPrecondition, FirestoreClient, FirestoreDocument,
    FirestoreError, FsValue, TxWrite,
};

const MAX_DELETE_BATCH_SIZE: u32 = 100;
const MAX_DELETE_PASSES: usize = 100;
const TX_RETRY_DELAYS_MS: [u64; 3] = [50, 150, 350];

/// Firestore-backed repository for `coach_conversations`, `messages`, and `usage_monthly`.
#[derive(Clone)]
pub struct FirestoreCoachRepo {
    client: Arc<FirestoreClient>,
}

impl FirestoreCoachRepo {
    /// Constructs a new [`FirestoreCoachRepo`].
    #[must_use]
    pub fn new(client: Arc<FirestoreClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl CoachRepo for FirestoreCoachRepo {
    async fn list_conversations(
        &self,
        uid: &UserId,
        limit: u32,
        cursor: Option<(DateTime<Utc>, String)>,
    ) -> Result<ConversationPage, CoachError> {
        let parent = format!("users/{uid}");
        let fetch_limit = i64::from(limit.saturating_add(1));
        let mut query = json!({
            "from": [{ "collectionId": "coach_conversations" }],
            "where": {
                "fieldFilter": {
                    "field": { "fieldPath": "archived" },
                    "op": "EQUAL",
                    "value": { "booleanValue": false }
                }
            },
            "orderBy": [{
                "field": { "fieldPath": "last_message_at" },
                "direction": "DESCENDING"
            }],
            "limit": fetch_limit
        });
        if let Some((cursor_ts, _cursor_id)) = cursor {
            let ts_val = FsValue::Timestamp(cursor_ts).to_json()?;
            query["startAt"] = json!({
                "values": [ts_val],
                "before": false
            });
        }

        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut items = Vec::with_capacity(docs.len());
        for doc in &docs {
            if let Some(conv) = decode_conversation(doc) {
                items.push(conv);
            }
        }
        let page_size = usize::try_from(limit).unwrap_or(20);
        let has_more = items.len() > page_size;
        items.truncate(page_size);
        let next_cursor = if has_more {
            items.last().map(|last| {
                logic::encode_conversation_cursor(last.last_message_at, last.id.as_str())
            })
        } else {
            None
        };

        Ok(ConversationPage {
            items,
            next_cursor,
            has_more,
            total_count: None,
        })
    }

    async fn create_conversation(
        &self,
        uid: &UserId,
        conversation: &ConversationRecord,
    ) -> Result<(), CoachError> {
        let path = format!("users/{uid}/coach_conversations/{}", conversation.id);
        let fields = encode_conversation(conversation);
        self.client.upsert_document(&path, &fields, None).await?;
        Ok(())
    }

    async fn get_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
    ) -> Result<Option<ConversationRecord>, CoachError> {
        let path = format!("users/{uid}/coach_conversations/{conversation_id}");
        let doc = self.client.get_document(&path).await?;
        Ok(doc
            .as_ref()
            .and_then(decode_conversation)
            .filter(|c| !c.archived))
    }

    async fn rename_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        title: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<Option<ConversationRecord>, CoachError> {
        let Some(mut existing) = self.get_conversation(uid, conversation_id).await? else {
            return Ok(None);
        };
        let path = format!("users/{uid}/coach_conversations/{conversation_id}");
        let mut fields = BTreeMap::new();
        fields.insert("title".to_owned(), FsValue::String(title.to_owned()));
        fields.insert("updated_at".to_owned(), FsValue::Timestamp(updated_at));
        self.client
            .upsert_document(&path, &fields, Some(&["title", "updated_at"]))
            .await?;
        existing.title = title.to_owned();
        existing.updated_at = updated_at;
        Ok(Some(existing))
    }

    async fn delete_conversation(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
    ) -> Result<bool, CoachError> {
        if self.get_conversation(uid, conversation_id).await?.is_none() {
            return Ok(false);
        }
        let messages_col = format!("users/{uid}/coach_conversations/{conversation_id}/messages");
        let mut cascade_complete = false;
        for _ in 0..MAX_DELETE_PASSES {
            let page = self
                .client
                .list_documents(&messages_col, MAX_DELETE_BATCH_SIZE, None)
                .await?;
            if page.documents.is_empty() {
                cascade_complete = true;
                break;
            }
            let writes: Vec<CommitWrite> = page
                .documents
                .iter()
                .filter_map(|doc| extract_doc_id(&doc.name))
                .map(|msg_id| CommitWrite {
                    doc_path: format!("{messages_col}/{msg_id}"),
                    op: CommitOp::Delete,
                })
                .collect();
            if writes.is_empty() {
                return Err(CoachError::Internal(anyhow::anyhow!(
                    "unable to parse message document IDs during cascade delete"
                )));
            }
            self.client.commit_writes(&writes).await?;
            if page.next_page_token.is_none()
                && page.documents.len() < usize::try_from(MAX_DELETE_BATCH_SIZE).unwrap_or(100)
            {
                cascade_complete = true;
                break;
            }
        }
        if !cascade_complete {
            return Err(CoachError::Conflict(
                "Conversation exceeds maximum cascade delete batch limit.".to_owned(),
            ));
        }
        let conv_path = format!("users/{uid}/coach_conversations/{conversation_id}");
        self.client.delete_document(&conv_path).await?;
        Ok(true)
    }

    async fn list_messages(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        limit: usize,
    ) -> Result<Vec<MessageRecord>, CoachError> {
        let parent = format!("users/{uid}/coach_conversations/{conversation_id}");
        let bounded = i64::try_from(limit.clamp(1, 200)).unwrap_or(100);
        let query = json!({
            "from": [{ "collectionId": "messages" }],
            "orderBy": [
                { "field": { "fieldPath": "created_at" }, "direction": "ASCENDING" },
                { "field": { "fieldPath": "sequence" }, "direction": "ASCENDING" }
            ],
            "limit": bounded
        });
        let docs = self.client.run_query(Some(&parent), &query).await?;
        let mut messages = Vec::with_capacity(docs.len());
        for doc in &docs {
            if let Some(msg) = decode_message(conversation_id, doc) {
                messages.push(msg);
            }
        }
        Ok(messages)
    }

    async fn append_message(
        &self,
        uid: &UserId,
        conversation_id: &ConversationId,
        input: AppendMessageInput,
    ) -> Result<MessageRecord, CoachError> {
        let conv_path = format!("users/{uid}/coach_conversations/{conversation_id}");
        let msg_path = format!("{conv_path}/messages/{}", input.id);

        let delays = TX_RETRY_DELAYS_MS
            .iter()
            .copied()
            .map(Some)
            .chain(std::iter::once(None));
        for maybe_delay_ms in delays {
            match self
                .try_append_message_tx(&conv_path, &msg_path, conversation_id, &input)
                .await
            {
                Ok(record) => return Ok(record),
                Err(CoachError::Storage(FirestoreError::Http {
                    status: Some(409), ..
                })) => {
                    let Some(ms) = maybe_delay_ms else {
                        break;
                    };
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                }
                Err(err) => return Err(err),
            }
        }

        Err(CoachError::Conflict(
            "Concurrent conversation update prevented message persistence.".to_owned(),
        ))
    }

    async fn record_usage_delta(
        &self,
        uid: &UserId,
        month: &str,
        delta: &UsageDelta,
    ) -> Result<(), CoachError> {
        logic::validate_month_key(month)?;
        let doc_path = format!("users/{uid}/usage_monthly/{month}");
        let mut init_fields = BTreeMap::new();
        init_fields.insert("id".to_owned(), FsValue::String(month.to_owned()));
        init_fields.insert("month".to_owned(), FsValue::String(month.to_owned()));
        init_fields.insert("schema_version".to_owned(), FsValue::Integer(1));
        let increments = build_usage_increments(delta);
        self.client
            .increment_document_fields(
                &doc_path,
                &init_fields,
                &["id", "month", "schema_version"],
                &increments,
            )
            .await?;
        Ok(())
    }
}

impl FirestoreCoachRepo {
    async fn try_append_message_tx(
        &self,
        conv_path: &str,
        msg_path: &str,
        conversation_id: &ConversationId,
        input: &AppendMessageInput,
    ) -> Result<MessageRecord, CoachError> {
        let tx = self.client.begin_transaction().await?;
        let fetched = match self
            .client
            .batch_get_documents(&[conv_path.to_owned()], Some(&tx))
            .await
        {
            Ok(docs) => docs,
            Err(err) => {
                let _ = self.client.rollback_transaction(&tx).await;
                return Err(CoachError::Storage(err));
            }
        };

        let Some(conv_meta) = fetched.into_iter().next().flatten() else {
            let _ = self.client.rollback_transaction(&tx).await;
            return Err(CoachError::NotFound("Conversation not found.".to_owned()));
        };
        let Some(conv) = decode_conversation(&conv_meta.document).filter(|c| !c.archived) else {
            let _ = self.client.rollback_transaction(&tx).await;
            return Err(CoachError::NotFound("Conversation not found.".to_owned()));
        };

        let next_sequence = conv.last_sequence.saturating_add(1);
        let preview = input
            .last_message_preview
            .clone()
            .unwrap_or_else(|| logic::build_message_preview(&input.content));
        let record = MessageRecord {
            id: input.id.clone(),
            conversation_id: conversation_id.clone(),
            sequence: next_sequence,
            role: input.role,
            content: logic::sanitize_stored_content(&input.content),
            intent: input.intent.clone(),
            provider: input.provider.clone(),
            model: input.model.clone(),
            decision_layer: input.decision_layer.clone(),
            tool_calls_summary: logic::bound_tool_summaries(input.tool_calls_summary.clone()),
            embedded_cards: logic::bound_embedded_cards(input.embedded_cards.clone()),
            usage: input.usage,
            correlation_id: input.correlation_id.clone(),
            created_at: input.created_at,
            updated_at: input.created_at,
        };

        let (parent_patch, parent_mask) = build_conversation_append_patch(&conv, &record, &preview);
        let writes = vec![
            TxWrite {
                doc_path: msg_path.to_owned(),
                op: CommitOp::Upsert {
                    fields: encode_message(&record),
                    update_mask: None,
                },
                precondition: Some(DocumentPrecondition::Exists(false)),
                update_transforms: Vec::new(),
            },
            TxWrite {
                doc_path: conv_path.to_owned(),
                op: CommitOp::Upsert {
                    fields: parent_patch,
                    update_mask: Some(parent_mask),
                },
                precondition: conv_meta.update_time.map(DocumentPrecondition::UpdateTime),
                update_transforms: Vec::new(),
            },
        ];

        if let Err(err) = self.client.commit_tx_writes(&writes, Some(&tx)).await {
            let _ = self.client.rollback_transaction(&tx).await;
            return Err(CoachError::Storage(err));
        }

        Ok(record)
    }
}

fn build_conversation_append_patch(
    conv: &ConversationRecord,
    msg: &MessageRecord,
    preview: &str,
) -> (BTreeMap<String, FsValue>, Vec<String>) {
    let mut fields = BTreeMap::new();
    fields.insert(
        "message_count".to_owned(),
        FsValue::Integer(conv.message_count.saturating_add(1)),
    );
    fields.insert("last_sequence".to_owned(), FsValue::Integer(msg.sequence));
    fields.insert(
        "last_message_at".to_owned(),
        FsValue::Timestamp(msg.created_at),
    );
    fields.insert(
        "last_message_preview".to_owned(),
        FsValue::String(preview.to_owned()),
    );
    fields.insert("updated_at".to_owned(), FsValue::Timestamp(msg.created_at));
    let mut mask = vec![
        "message_count".to_owned(),
        "last_sequence".to_owned(),
        "last_message_at".to_owned(),
        "last_message_preview".to_owned(),
        "updated_at".to_owned(),
    ];
    if let Some(ref intent) = msg.intent {
        fields.insert("last_intent".to_owned(), FsValue::String(intent.clone()));
        mask.push("last_intent".to_owned());
    }
    if let Some(usage) = msg.usage {
        fields.insert(
            "total_input_tokens".to_owned(),
            FsValue::Integer(conv.total_input_tokens.saturating_add(usage.input_tokens)),
        );
        fields.insert(
            "total_output_tokens".to_owned(),
            FsValue::Integer(conv.total_output_tokens.saturating_add(usage.output_tokens)),
        );
        fields.insert(
            "total_cost_micro_usd".to_owned(),
            FsValue::Integer(
                conv.total_cost_micro_usd
                    .saturating_add(usage.estimated_cost_micro_usd),
            ),
        );
        mask.push("total_input_tokens".to_owned());
        mask.push("total_output_tokens".to_owned());
        mask.push("total_cost_micro_usd".to_owned());
    }
    (fields, mask)
}

fn build_usage_increments(delta: &UsageDelta) -> Vec<(String, i64)> {
    let mut inc = Vec::new();
    let pairs = [
        ("llm_requests", delta.llm_requests),
        ("llm_input_tokens", delta.llm_input_tokens),
        ("llm_output_tokens", delta.llm_output_tokens),
        ("llm_cost_micro_usd", delta.llm_cost_micro_usd),
        ("jev_requests", delta.jev_requests),
        ("jev_input_tokens", delta.jev_input_tokens),
        ("jev_output_tokens", delta.jev_output_tokens),
        ("jev_cost_micro_usd", delta.jev_cost_micro_usd),
        ("sync_manual_count", delta.sync_manual_count),
        ("sync_cron_count", delta.sync_cron_count),
        ("sync_provider_requests", delta.sync_provider_requests),
        ("fit_files_parsed", delta.fit_files_parsed),
        ("proposals_generated", delta.proposals_generated),
    ];
    for (name, val) in pairs {
        if val != 0 {
            inc.push((name.to_owned(), val));
        }
    }
    if let Some(raw_provider) = delta.provider.as_deref()
        && let Some(safe_key) = logic::sanitize_provider_key(raw_provider)
    {
        let fields = logic::provider_counter_fields(safe_key);
        let reqs = delta.llm_requests.saturating_add(delta.jev_requests);
        let in_tok = delta
            .llm_input_tokens
            .saturating_add(delta.jev_input_tokens);
        let out_tok = delta
            .llm_output_tokens
            .saturating_add(delta.jev_output_tokens);
        let cost = delta
            .llm_cost_micro_usd
            .saturating_add(delta.jev_cost_micro_usd);
        if reqs != 0 {
            inc.push((fields["requests"].clone(), reqs));
        }
        if in_tok != 0 {
            inc.push((fields["input_tokens"].clone(), in_tok));
        }
        if out_tok != 0 {
            inc.push((fields["output_tokens"].clone(), out_tok));
        }
        if cost != 0 {
            inc.push((fields["cost_micro_usd"].clone(), cost));
        }
    }
    inc
}

fn encode_conversation(conv: &ConversationRecord) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert(
        "id".to_owned(),
        FsValue::String(conv.id.as_str().to_owned()),
    );
    f.insert("title".to_owned(), FsValue::String(conv.title.clone()));
    f.insert(
        "proposal_id".to_owned(),
        conv.proposal_id
            .as_ref()
            .map_or(FsValue::Null, |p| FsValue::String(p.as_str().to_owned())),
    );
    f.insert(
        "plan_id".to_owned(),
        conv.plan_id
            .as_ref()
            .map_or(FsValue::Null, |p| FsValue::String(p.as_str().to_owned())),
    );
    f.insert("archived".to_owned(), FsValue::Boolean(conv.archived));
    f.insert(
        "message_count".to_owned(),
        FsValue::Integer(conv.message_count),
    );
    f.insert(
        "last_sequence".to_owned(),
        FsValue::Integer(conv.last_sequence),
    );
    f.insert(
        "last_message_at".to_owned(),
        FsValue::Timestamp(conv.last_message_at),
    );
    f.insert(
        "last_intent".to_owned(),
        opt_string(conv.last_intent.clone()),
    );
    f.insert(
        "last_message_preview".to_owned(),
        opt_string(conv.last_message_preview.clone()),
    );
    f.insert(
        "active_plan_ids".to_owned(),
        FsValue::Array(
            conv.active_plan_ids
                .iter()
                .map(|p| FsValue::String(p.clone()))
                .collect(),
        ),
    );
    f.insert(
        "total_input_tokens".to_owned(),
        FsValue::Integer(conv.total_input_tokens),
    );
    f.insert(
        "total_output_tokens".to_owned(),
        FsValue::Integer(conv.total_output_tokens),
    );
    f.insert(
        "total_cost_micro_usd".to_owned(),
        FsValue::Integer(conv.total_cost_micro_usd),
    );
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(conv.created_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(conv.updated_at));
    f
}

fn decode_conversation(doc: &FirestoreDocument) -> Option<ConversationRecord> {
    let f = &doc.fields;
    let id_str = f.get("id").and_then(FsValue::as_str)?;
    let id = ConversationId::new(id_str).ok()?;
    let created_at = f.get("created_at").and_then(FsValue::as_timestamp)?;
    let updated_at = f
        .get("updated_at")
        .and_then(FsValue::as_timestamp)
        .unwrap_or(created_at);
    let last_message_at = f
        .get("last_message_at")
        .and_then(FsValue::as_timestamp)
        .unwrap_or(updated_at);
    let active_plan_ids = f
        .get("active_plan_ids")
        .and_then(FsValue::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Some(ConversationRecord {
        id,
        title: f
            .get("title")
            .and_then(FsValue::as_str)
            .unwrap_or("Coaching thread")
            .to_owned(),
        proposal_id: f
            .get("proposal_id")
            .and_then(FsValue::as_str)
            .and_then(|s| ProposalId::new(s).ok()),
        plan_id: f
            .get("plan_id")
            .and_then(FsValue::as_str)
            .and_then(|s| PlanId::new(s).ok()),
        archived: f
            .get("archived")
            .and_then(FsValue::as_bool)
            .unwrap_or(false),
        message_count: f
            .get("message_count")
            .and_then(FsValue::as_i64)
            .unwrap_or(0),
        last_sequence: f
            .get("last_sequence")
            .and_then(FsValue::as_i64)
            .unwrap_or(0),
        last_message_at,
        last_intent: f
            .get("last_intent")
            .and_then(FsValue::as_str)
            .map(str::to_owned),
        last_message_preview: f
            .get("last_message_preview")
            .and_then(FsValue::as_str)
            .map(str::to_owned),
        active_plan_ids,
        total_input_tokens: f
            .get("total_input_tokens")
            .and_then(FsValue::as_i64)
            .unwrap_or(0),
        total_output_tokens: f
            .get("total_output_tokens")
            .and_then(FsValue::as_i64)
            .unwrap_or(0),
        total_cost_micro_usd: f
            .get("total_cost_micro_usd")
            .and_then(FsValue::as_i64)
            .unwrap_or(0),
        created_at,
        updated_at,
    })
}

fn encode_message(msg: &MessageRecord) -> BTreeMap<String, FsValue> {
    let mut f = BTreeMap::new();
    f.insert("id".to_owned(), FsValue::String(msg.id.as_str().to_owned()));
    f.insert(
        "conversation_id".to_owned(),
        FsValue::String(msg.conversation_id.as_str().to_owned()),
    );
    f.insert("sequence".to_owned(), FsValue::Integer(msg.sequence));
    let role_str = match msg.role {
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::System => "system",
        MessageRole::Tool => "tool",
    };
    f.insert("role".to_owned(), FsValue::String(role_str.to_owned()));
    f.insert("content".to_owned(), FsValue::String(msg.content.clone()));
    f.insert("intent".to_owned(), opt_string(msg.intent.clone()));
    f.insert("provider".to_owned(), opt_string(msg.provider.clone()));
    f.insert("model".to_owned(), opt_string(msg.model.clone()));
    f.insert(
        "decision_layer".to_owned(),
        opt_string(msg.decision_layer.clone()),
    );
    f.insert(
        "tool_calls_summary".to_owned(),
        FsValue::Array(
            msg.tool_calls_summary
                .iter()
                .map(encode_tool_summary)
                .collect(),
        ),
    );
    f.insert(
        "embedded_cards".to_owned(),
        FsValue::Array(
            msg.embedded_cards
                .iter()
                .map(encode_embedded_card)
                .collect(),
        ),
    );
    f.insert(
        "usage".to_owned(),
        msg.usage.map_or(FsValue::Null, encode_message_usage),
    );
    f.insert(
        "correlation_id".to_owned(),
        FsValue::String(msg.correlation_id.clone()),
    );
    f.insert("schema_version".to_owned(), FsValue::Integer(1));
    f.insert("created_at".to_owned(), FsValue::Timestamp(msg.created_at));
    f.insert("updated_at".to_owned(), FsValue::Timestamp(msg.updated_at));
    f
}

fn decode_message(
    conversation_id: &ConversationId,
    doc: &FirestoreDocument,
) -> Option<MessageRecord> {
    let f = &doc.fields;
    let id = MessageId::new(f.get("id").and_then(FsValue::as_str)?).ok()?;
    let role = match f.get("role").and_then(FsValue::as_str)? {
        "user" => MessageRole::User,
        "assistant" => MessageRole::Assistant,
        "system" => MessageRole::System,
        "tool" => MessageRole::Tool,
        _ => return None,
    };
    let created_at = f.get("created_at").and_then(FsValue::as_timestamp)?;
    let updated_at = f
        .get("updated_at")
        .and_then(FsValue::as_timestamp)
        .unwrap_or(created_at);
    let tool_calls_summary = f
        .get("tool_calls_summary")
        .and_then(FsValue::as_array)
        .map(|arr| arr.iter().filter_map(decode_tool_summary).collect())
        .unwrap_or_default();
    let embedded_cards = f
        .get("embedded_cards")
        .and_then(FsValue::as_array)
        .map(|arr| arr.iter().filter_map(decode_embedded_card).collect())
        .unwrap_or_default();
    let usage = f.get("usage").and_then(decode_message_usage);

    Some(MessageRecord {
        id,
        conversation_id: conversation_id.clone(),
        sequence: f.get("sequence").and_then(FsValue::as_i64).unwrap_or(0),
        role,
        content: f
            .get("content")
            .and_then(FsValue::as_str)
            .unwrap_or_default()
            .to_owned(),
        intent: f.get("intent").and_then(FsValue::as_str).map(str::to_owned),
        provider: f
            .get("provider")
            .and_then(FsValue::as_str)
            .map(str::to_owned),
        model: f.get("model").and_then(FsValue::as_str).map(str::to_owned),
        decision_layer: f
            .get("decision_layer")
            .and_then(FsValue::as_str)
            .map(str::to_owned),
        tool_calls_summary,
        embedded_cards,
        usage,
        correlation_id: f
            .get("correlation_id")
            .and_then(FsValue::as_str)
            .unwrap_or_default()
            .to_owned(),
        created_at,
        updated_at,
    })
}

fn encode_tool_summary(tc: &StoredToolCallSummary) -> FsValue {
    let mut m = BTreeMap::new();
    m.insert(
        "tool_call_id".to_owned(),
        FsValue::String(tc.tool_call_id.clone()),
    );
    m.insert(
        "tool_name".to_owned(),
        FsValue::String(tc.tool_name.clone()),
    );
    m.insert("status".to_owned(), FsValue::String(tc.status.clone()));
    m.insert("latency_ms".to_owned(), FsValue::Integer(tc.latency_ms));
    m.insert(
        "args_summary".to_owned(),
        FsValue::String(tc.args_summary.clone()),
    );
    m.insert(
        "result_summary".to_owned(),
        FsValue::String(tc.result_summary.clone()),
    );
    FsValue::Map(m)
}

fn decode_tool_summary(val: &FsValue) -> Option<StoredToolCallSummary> {
    let m = val.as_map()?;
    let tool_name = m.get("tool_name").and_then(FsValue::as_str)?.to_owned();
    let tool_call_id = m
        .get("tool_call_id")
        .and_then(FsValue::as_str)
        .unwrap_or(&tool_name)
        .to_owned();
    Some(StoredToolCallSummary {
        tool_call_id,
        tool_name,
        status: m
            .get("status")
            .and_then(FsValue::as_str)
            .unwrap_or("ok")
            .to_owned(),
        latency_ms: m.get("latency_ms").and_then(FsValue::as_i64).unwrap_or(0),
        args_summary: m
            .get("args_summary")
            .and_then(FsValue::as_str)
            .unwrap_or_default()
            .to_owned(),
        result_summary: m
            .get("result_summary")
            .and_then(FsValue::as_str)
            .unwrap_or_default()
            .to_owned(),
    })
}

fn encode_embedded_card(card: &StoredEmbeddedCard) -> FsValue {
    let mut m = BTreeMap::new();
    match card {
        StoredEmbeddedCard::ProposalCard {
            proposal_id,
            headline,
            status,
            diff_summary,
            proposal_json,
        } => {
            m.insert(
                "kind".to_owned(),
                FsValue::String("proposal_card".to_owned()),
            );
            m.insert(
                "proposal_id".to_owned(),
                FsValue::String(proposal_id.clone()),
            );
            m.insert("headline".to_owned(), FsValue::String(headline.clone()));
            m.insert("status".to_owned(), FsValue::String(status.clone()));
            m.insert(
                "diff_summary".to_owned(),
                FsValue::String(diff_summary.clone()),
            );
            m.insert(
                "proposal_json".to_owned(),
                opt_string(proposal_json.clone()),
            );
        }
        StoredEmbeddedCard::FormCueCard {
            exercise_name,
            cues,
            youtube_search_url,
        } => {
            m.insert(
                "kind".to_owned(),
                FsValue::String("form_cue_card".to_owned()),
            );
            m.insert(
                "exercise_name".to_owned(),
                FsValue::String(exercise_name.clone()),
            );
            m.insert(
                "cues".to_owned(),
                FsValue::Array(cues.iter().map(|c| FsValue::String(c.clone())).collect()),
            );
            m.insert(
                "youtube_search_url".to_owned(),
                FsValue::String(youtube_search_url.clone()),
            );
        }
    }
    FsValue::Map(m)
}

fn decode_embedded_card(val: &FsValue) -> Option<StoredEmbeddedCard> {
    let m = val.as_map()?;
    match m.get("kind").and_then(FsValue::as_str)? {
        "proposal_card" => Some(StoredEmbeddedCard::ProposalCard {
            proposal_id: m.get("proposal_id").and_then(FsValue::as_str)?.to_owned(),
            headline: m
                .get("headline")
                .and_then(FsValue::as_str)
                .unwrap_or_default()
                .to_owned(),
            status: m
                .get("status")
                .and_then(FsValue::as_str)
                .unwrap_or("pending")
                .to_owned(),
            diff_summary: m
                .get("diff_summary")
                .and_then(FsValue::as_str)
                .unwrap_or_default()
                .to_owned(),
            proposal_json: m
                .get("proposal_json")
                .and_then(FsValue::as_str)
                .map(str::to_owned),
        }),
        "form_cue_card" => {
            let url = m.get("youtube_search_url").and_then(FsValue::as_str)?;
            if !is_safe_youtube_search_url(url) {
                return None;
            }
            let cues = m
                .get("cues")
                .and_then(FsValue::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            Some(StoredEmbeddedCard::FormCueCard {
                exercise_name: m.get("exercise_name").and_then(FsValue::as_str)?.to_owned(),
                cues,
                youtube_search_url: url.to_owned(),
            })
        }
        _ => None,
    }
}

fn encode_message_usage(usage: StoredMessageUsage) -> FsValue {
    let mut m = BTreeMap::new();
    m.insert(
        "input_tokens".to_owned(),
        FsValue::Integer(usage.input_tokens),
    );
    m.insert(
        "output_tokens".to_owned(),
        FsValue::Integer(usage.output_tokens),
    );
    m.insert("jev_calls".to_owned(), FsValue::Integer(usage.jev_calls));
    m.insert(
        "estimated_cost_micro_usd".to_owned(),
        FsValue::Integer(usage.estimated_cost_micro_usd),
    );
    FsValue::Map(m)
}

fn decode_message_usage(val: &FsValue) -> Option<StoredMessageUsage> {
    let m = val.as_map()?;
    Some(StoredMessageUsage {
        input_tokens: m.get("input_tokens").and_then(FsValue::as_i64).unwrap_or(0),
        output_tokens: m
            .get("output_tokens")
            .and_then(FsValue::as_i64)
            .unwrap_or(0),
        jev_calls: m.get("jev_calls").and_then(FsValue::as_i64).unwrap_or(0),
        estimated_cost_micro_usd: m
            .get("estimated_cost_micro_usd")
            .and_then(FsValue::as_i64)
            .unwrap_or(0),
    })
}

fn opt_string(val: Option<String>) -> FsValue {
    val.map_or(FsValue::Null, FsValue::String)
}

fn extract_doc_id(resource_name: &str) -> Option<&str> {
    resource_name
        .rsplit('/')
        .next()
        .filter(|seg| !seg.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firestore::StaticTokenProvider;
    use axum::http::StatusCode;
    use axum::routing::post;
    use axum::{Json, Router};
    use chrono::TimeZone;
    use serde_json::Value;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;
    use tokio::sync::Mutex;

    async fn spawn_mock_firestore_server()
    -> (String, Arc<Mutex<Vec<Value>>>, tokio::task::JoinHandle<()>) {
        let commits: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let commits_ref = Arc::clone(&commits);
        let commit_calls = Arc::new(AtomicUsize::new(0));
        let commit_calls_ref = Arc::clone(&commit_calls);

        let app = Router::new()
            .route(
                "/v1/projects/test-proj/databases/(default)/documents:beginTransaction",
                post(|| async { Json(json!({ "transaction": "tx-1" })) }),
            )
            .route(
                "/v1/projects/test-proj/databases/(default)/documents:batchGet",
                post(|| async {
                    Json(json!([{
                        "found": {
                            "name": "projects/test-proj/databases/(default)/documents/users/u1/coach_conversations/conv-1",
                            "updateTime": "2026-12-31T08:00:00.000000Z",
                            "fields": {
                                "id": { "stringValue": "conv-1" },
                                "title": { "stringValue": "Chat" },
                                "archived": { "booleanValue": false },
                                "message_count": { "integerValue": "2" },
                                "last_sequence": { "integerValue": "2" },
                                "created_at": { "timestampValue": "2026-12-31T08:00:00.000000Z" },
                                "updated_at": { "timestampValue": "2026-12-31T08:00:00.000000Z" }
                            }
                        }
                    }]))
                }),
            )
            .route(
                "/v1/projects/test-proj/databases/(default)/documents:commit",
                post(move |Json(body): Json<Value>| {
                    let commits = Arc::clone(&commits_ref);
                    let calls = Arc::clone(&commit_calls_ref);
                    async move {
                        let attempt = calls.fetch_add(1, Ordering::SeqCst);
                        commits.lock().await.push(body);
                        if attempt == 0 {
                            return (
                                StatusCode::CONFLICT,
                                Json(json!({ "error": { "status": "ABORTED" } })),
                            );
                        }
                        (StatusCode::OK, Json(json!({ "writeResults": [] })))
                    }
                }),
            )
            .route(
                "/v1/projects/test-proj/databases/(default)/documents:rollback",
                post(|| async { Json(json!({})) }),
            );

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let base = format!("http://{addr}/v1/projects/test-proj/databases/(default)/documents");
        (base, commits, handle)
    }

    #[tokio::test]
    async fn test_firestore_coach_repo_tx_append_and_atomic_usage_increments() {
        let (base, commits, handle) = spawn_mock_firestore_server().await;
        let client = FirestoreClient::new_with_base_url(
            "test-proj",
            base,
            Arc::new(StaticTokenProvider("owner".to_owned())),
        )
        .unwrap();
        let repo = FirestoreCoachRepo::new(Arc::new(client));
        let uid = UserId::new("u1").unwrap();
        let cid = ConversationId::new("conv-1").unwrap();
        let ts = Utc.with_ymd_and_hms(2026, 12, 31, 8, 5, 0).unwrap();

        let msg = repo
            .append_message(
                &uid,
                &cid,
                AppendMessageInput {
                    id: MessageId::new("msg-3").unwrap(),
                    role: MessageRole::Assistant,
                    content: "Steady aerobic today.".to_owned(),
                    intent: Some("general_qa".to_owned()),
                    provider: Some("gemini".to_owned()),
                    model: Some("gemini-3.5-flash-lite".to_owned()),
                    decision_layer: Some("jev".to_owned()),
                    tool_calls_summary: Vec::new(),
                    embedded_cards: vec![StoredEmbeddedCard::FormCueCard {
                        exercise_name: "Unsafe".to_owned(),
                        cues: vec!["x".to_owned()],
                        youtube_search_url: "https://evil.example/phish".to_owned(),
                    }],
                    usage: None,
                    correlation_id: "corr-1".to_owned(),
                    created_at: ts,
                    last_message_preview: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(msg.sequence, 3);
        assert!(msg.embedded_cards.is_empty());

        repo.record_usage_delta(
            &uid,
            "2026-12",
            &UsageDelta::for_llm("gemini", 1, 500, 100, 400),
        )
        .await
        .unwrap();

        let recorded = commits.lock().await;
        assert_eq!(recorded.len(), 3); // 1st 409 tx commit + retry tx commit + usage increment commit
        assert_eq!(
            recorded[1]["writes"][1]["currentDocument"]["updateTime"],
            "2026-12-31T08:00:00.000000Z"
        );
        let transforms = recorded[2]["writes"][0]["updateTransforms"]
            .as_array()
            .unwrap();
        assert!(transforms.iter().any(|t| {
            t["fieldPath"] == "llm_cost_micro_usd" && t["increment"]["integerValue"] == "400"
        }));
        assert!(transforms.iter().any(|t| {
            t["fieldPath"] == "by_provider.gemini.cost_micro_usd"
                && t["increment"]["integerValue"] == "400"
        }));
        assert!(
            transforms
                .iter()
                .any(|t| t["fieldPath"] == "updated_at" && t["setToServerValue"] == "REQUEST_TIME")
        );
        drop(recorded);
        handle.abort();
    }
}

#[cfg(test)]
#[path = "firestore_repo_test.rs"]
mod extra_tests;
