//! Wire DTOs (`snake_case`), SSE event payloads, and persistence records for `coach`.

use axum::response::sse::Event;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use switchback_domain::{
    CoachPersona, ConversationId, DecisionLayer, MessageId, MessageRole, PlanId, PlanKind,
    PlanPriority, Proposal, ProposalDiffOp, ProposalId, RecommendedAction, RecoverySensitivity,
    SportCategory, WorkoutId, WorkoutIntensity,
};
use utoipa::{IntoParams, ToSchema};
use validator::Validate;

use crate::features::coach::error::CoachError;

/// Maximum length of a conversation title in characters.
pub const MAX_CONVERSATION_TITLE_CHARS: usize = 120;
/// Maximum length of an incoming user message in characters (`api_contracts.md` §10).
pub const MAX_MESSAGE_CONTENT_CHARS: usize = 4_000;
/// Maximum length of a stored message `content` field (`db_contracts.md` §2.13).
pub const MAX_STORED_CONTENT_CHARS: usize = 32_768;
/// Maximum number of tool call summaries stored per message (`db_contracts.md` §2.13).
pub const MAX_TOOL_CALL_SUMMARIES: usize = 16;
/// Maximum number of embedded cards stored per message (`db_contracts.md` §2.13).
pub const MAX_EMBEDDED_CARDS: usize = 10;
/// Maximum tool-calling loop iterations per assistant turn.
pub const MAX_TOOL_ROUNDS: usize = 4;
/// Default page size for conversation listing.
pub const DEFAULT_LIST_LIMIT: u32 = 20;
/// Maximum page size for conversation listing.
pub const MAX_LIST_LIMIT: u32 = 100;
/// Default title assigned when a new conversation omits `title`.
pub const DEFAULT_CONVERSATION_TITLE: &str = "New coaching thread";

/// Wire intent values exposed on SSE `meta` and `usage` per `api_contracts.md` §10.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CoachIntentWire {
    /// General Q&A or telemetry questions.
    GeneralQa,
    /// Explanation of a workout or proposal adjustment.
    ExplainAdjustment,
    /// Request to draft a new training plan.
    CreatePlan,
    /// Request to modify, swap, move, or downgrade scheduled sessions.
    ModifyPlan,
    /// Exercise form cues, drills, or mobility requests.
    FormGuidance,
    /// Recovery triage, illness, travel, injury, or life-event discussion.
    RecoveryTriage,
}

impl CoachIntentWire {
    /// Returns the canonical lowercase `snake_case` wire string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GeneralQa => "general_qa",
            Self::ExplainAdjustment => "explain_adjustment",
            Self::CreatePlan => "create_plan",
            Self::ModifyPlan => "modify_plan",
            Self::FormGuidance => "form_guidance",
            Self::RecoveryTriage => "recovery_triage",
        }
    }
}

/// Query parameters for `GET /api/v1/coach/conversations`.
#[derive(Debug, Default, Clone, Deserialize, IntoParams)]
pub struct ListConversationsQuery {
    /// Maximum number of conversations to return (`1..=100`, default `20`).
    pub limit: Option<u32>,
    /// Opaque keyset pagination cursor returned from a previous page.
    pub cursor: Option<String>,
}

/// Summary card returned in conversation listings and rename responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ConversationSummaryDto {
    /// Conversation identifier.
    pub conversation_id: String,
    /// Conversation title.
    pub title: String,
    /// Optional linked/escalated proposal identifier.
    pub proposal_id: Option<String>,
    /// Optional linked plan identifier.
    pub plan_id: Option<String>,
    /// Total persisted message count.
    pub message_count: i64,
    /// Truncated preview snippet of the latest message.
    pub last_message_preview: Option<String>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Paginated conversation list envelope matching `api_contracts.md` §1.4 and §10.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ConversationListResponse {
    /// Ordered conversation summaries (`updated_at DESC`).
    pub items: Vec<ConversationSummaryDto>,
    /// Opaque cursor for the next page, or `null` when exhausted.
    pub next_cursor: Option<String>,
    /// Whether additional pages exist.
    pub has_more: bool,
    /// Optional total conversation count (populated in memory mode).
    pub total_count: Option<i64>,
}

/// Request payload for `POST /api/v1/coach/conversations`.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct CreateConversationRequest {
    /// Optional conversation title (`1..=120` chars when provided).
    pub title: Option<String>,
    /// Optional escalated proposal identifier.
    pub proposal_id: Option<String>,
    /// Optional primary plan context identifier.
    pub plan_id: Option<String>,
}

/// Request payload for `PATCH /api/v1/coach/conversations/{conversation_id}`.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct RenameConversationRequest {
    /// Updated conversation title (`1..=120` chars after trimming).
    pub title: String,
}

/// Request payload for `POST /api/v1/coach/conversations/{conversation_id}/messages`.
#[derive(Debug, Clone, Deserialize, Validate, ToSchema)]
pub struct SendMessageRequest {
    /// Athlete message text (trimmed length `1..=4000`).
    pub content: String,
    /// Optional client-side correlation identifier (`1..=100` chars).
    pub client_message_id: Option<String>,
}

/// Optional request body for inline proposal accept.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct AcceptProposalNoteRequest {
    /// Optional acceptance note (`<= 500` chars).
    pub note: Option<String>,
}

/// Optional request body for inline proposal dismiss.
#[derive(Debug, Default, Clone, Deserialize, Validate, ToSchema)]
pub struct DismissProposalReasonRequest {
    /// Optional dismissal reason (`<= 500` chars).
    pub reason: Option<String>,
}

/// Tool call summary entry exposed on messages and `event: tool_call`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ToolCallSummaryDto {
    /// Tool invocation identifier.
    pub tool_call_id: String,
    /// Allowlisted tool name.
    pub name: String,
    /// Execution status (`"started" | "completed" | "failed"`).
    pub status: String,
    /// Concise bounded human-readable summary.
    pub summary: String,
}

/// Risk scores sub-object embedded in [`ProposalCardDto`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ProposalRiskScoresDto {
    /// Overtraining risk probability (`0.0..=1.0`).
    pub overtraining_risk: f64,
    /// Missed key session risk probability (`0.0..=1.0`).
    pub missed_key_session: f64,
    /// Schedule conflict risk probability (`0.0..=1.0`).
    pub schedule_conflict: f64,
    /// Overall triage confidence (`0.0..=1.0`).
    pub confidence: f64,
}

/// Diff item embedded in [`ProposalCardDto`] matching `api_contracts.md` §9.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ProposalDiffDto {
    /// Diff item identifier.
    pub diff_id: String,
    /// Allowlisted operation (`modify_session | move_session | skip_session | add_session | scale_load`).
    pub operation: String,
    /// Target plan identifier.
    pub plan_id: String,
    /// Target plan priority (`primary | supporting`).
    pub plan_priority: String,
    /// Optional target session identifier.
    pub session_id: Option<String>,
    /// Previous session/plan snapshot JSON, if applicable.
    #[schema(value_type = Option<Object>)]
    pub before: Option<Value>,
    /// Proposed session/plan snapshot JSON, if applicable.
    #[schema(value_type = Option<Object>)]
    pub after: Option<Value>,
}

/// Full proposal card payload matching `ProposalResponse` in `api_contracts.md` §9.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ProposalCardDto {
    /// Proposal identifier.
    pub proposal_id: String,
    /// Lifecycle status (`pending | accepted | dismissed | escalated | superseded | expired`).
    pub status: String,
    /// Trigger source (`sync | life_event | coach | manual`).
    pub trigger: String,
    /// Derived severity badge (`info | caution | critical`).
    pub severity: String,
    /// Crisp card headline.
    pub title: String,
    /// Data-backed situational brief.
    pub situational_brief: String,
    /// Trade-off rationale.
    pub rationale: String,
    /// Recommended action (`keep_plan | downgrade_today | swap_rest | restructure_week`).
    pub recommended_action: String,
    /// Originating decision layer (`deterministic | jev | llm_fallback | mock`).
    pub decision_layer: String,
    /// Triage risk score breakdown.
    pub risk_scores: ProposalRiskScoresDto,
    /// Affected plan identifiers.
    pub affected_plan_ids: Vec<String>,
    /// Structured diff mutations.
    pub diffs: Vec<ProposalDiffDto>,
    /// Escalated coach conversation identifier, if any.
    pub escalated_conversation_id: Option<String>,
    /// Optional user decision note or dismissal reason.
    pub decision_note: Option<String>,
    /// Decision timestamp (UTC), if decided.
    pub decided_at: Option<DateTime<Utc>>,
    /// Expiration timestamp (UTC).
    pub expires_at: DateTime<Utc>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

impl From<&Proposal> for ProposalCardDto {
    fn from(proposal: &Proposal) -> Self {
        let severity = derive_severity(
            proposal.overtraining_risk,
            proposal.schedule_conflict,
            proposal.recommended_action,
        );
        let diffs = proposal
            .diffs
            .iter()
            .map(|diff| ProposalDiffDto {
                diff_id: diff.diff_id.clone(),
                operation: enum_to_wire(&diff.operation),
                plan_id: diff.plan_id.as_str().to_owned(),
                plan_priority: enum_to_wire(&diff.plan_priority),
                session_id: diff.session_id.as_ref().map(|s| s.as_str().to_owned()),
                before: diff
                    .before
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok()),
                after: diff
                    .after
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok()),
            })
            .collect();
        Self {
            proposal_id: proposal.id.as_str().to_owned(),
            status: enum_to_wire(&proposal.status),
            trigger: enum_to_wire(&proposal.trigger),
            severity: severity.to_owned(),
            title: proposal.title.clone(),
            situational_brief: proposal.situational_brief.clone(),
            rationale: proposal.rationale.clone(),
            recommended_action: enum_to_wire(&proposal.recommended_action),
            decision_layer: enum_to_wire(&proposal.decision_layer),
            risk_scores: ProposalRiskScoresDto {
                overtraining_risk: proposal.overtraining_risk,
                missed_key_session: proposal.missed_key_session,
                schedule_conflict: proposal.schedule_conflict,
                confidence: proposal.confidence,
            },
            affected_plan_ids: proposal
                .affected_plan_ids
                .iter()
                .map(|p| p.as_str().to_owned())
                .collect(),
            diffs,
            escalated_conversation_id: proposal
                .conversation_id
                .as_ref()
                .map(|c| c.as_str().to_owned()),
            decision_note: proposal.decision_note.clone(),
            decided_at: proposal.decided_at,
            expires_at: proposal.expires_at,
            created_at: proposal.created_at,
            updated_at: proposal.updated_at,
        }
    }
}

/// Structured biomechanical form cue card attached to a coach message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FormCueDto {
    /// Exercise or drill name.
    pub exercise: String,
    /// Actionable form checkpoints.
    pub cues: Vec<String>,
    /// Server-built safe `https://www.youtube.com/results?search_query=...` URL.
    pub youtube_search_url: String,
}

/// Usage metadata attached to assistant messages and SSE `done` events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct MessageUsageDto {
    /// LLM provider (`"gemini" | "openrouter" | "mock"`).
    pub provider: String,
    /// Exact model identifier returned/used.
    pub model: String,
    /// Decision layer (`"deterministic" | "jev" | "llm_fallback" | "mock"`).
    pub decision_layer: String,
    /// Mapped coach wire intent (`general_qa | explain_adjustment | create_plan | modify_plan | form_guidance | recovery_triage`).
    pub intent: String,
    /// Total input tokens across the turn.
    pub input_tokens: u64,
    /// Total output tokens across the turn.
    pub output_tokens: u64,
    /// Display-only estimated cost in USD (persisted math stays integer micro-USD).
    pub estimated_cost_usd: f64,
}

/// Single persisted coach message returned inside [`ConversationDetailResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CoachMessageDto {
    /// Message identifier.
    pub message_id: String,
    /// Author role (`"user" | "assistant" | "system" | "tool"`).
    pub role: String,
    /// Plain/Markdown message text.
    pub content: String,
    /// Bounded tool call summaries.
    pub tool_calls: Vec<ToolCallSummaryDto>,
    /// Embedded inline proposal cards.
    pub proposal_cards: Vec<ProposalCardDto>,
    /// Embedded biomechanical form cue cards with safe `YouTube` search URLs.
    pub form_cues: Vec<FormCueDto>,
    /// Optional token/cost accounting metadata (populated on assistant turns).
    pub usage: Option<MessageUsageDto>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
}

/// Full conversation transcript returned by `POST /coach/conversations` and `GET /coach/conversations/{id}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ConversationDetailResponse {
    /// Conversation identifier.
    pub conversation_id: String,
    /// Conversation title.
    pub title: String,
    /// Optional linked/escalated proposal identifier.
    pub proposal_id: Option<String>,
    /// Optional linked plan identifier.
    pub plan_id: Option<String>,
    /// Chronologically ordered conversation messages (`created_at ASC, sequence ASC`).
    pub messages: Vec<CoachMessageDto>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Response body for `POST /api/v1/coach/conversations/{id}/proposals/{proposal_id}/accept`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CoachAcceptProposalResponse {
    /// Conversation identifier where the proposal was accepted.
    pub conversation_id: String,
    /// Updated proposal card (`status: "accepted"`).
    pub proposal: ProposalCardDto,
    /// Plan identifiers mutated by applying the proposal diffs.
    pub updated_plan_ids: Vec<String>,
    /// Session identifiers mutated by applying the proposal diffs.
    pub updated_session_ids: Vec<String>,
}

/// Response body for `POST /api/v1/coach/conversations/{id}/proposals/{proposal_id}/dismiss`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CoachDismissProposalResponse {
    /// Conversation identifier where the proposal was dismissed.
    pub conversation_id: String,
    /// Updated proposal card (`status: "dismissed"`).
    pub proposal: ProposalCardDto,
}

/// SSE `meta` payload (always first event on `POST .../messages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SseMetaEvent {
    /// Conversation identifier.
    pub conversation_id: String,
    /// Persisted user message identifier.
    pub user_message_id: String,
    /// Pre-assigned assistant message identifier.
    pub assistant_message_id: String,
    /// Decision layer attribution (`deterministic | jev | llm_fallback | mock`).
    pub decision_layer: String,
    /// Wire intent (`general_qa | explain_adjustment | create_plan | modify_plan | form_guidance | recovery_triage`).
    pub intent: String,
    /// Resolved LLM provider name.
    pub provider: String,
    /// Resolved LLM model name.
    pub model: String,
    /// Request correlation identifier.
    pub correlation_id: String,
}

/// SSE `tool_call` payload emitted on `"started"`, `"completed"`, and `"failed"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SseToolCallEvent {
    /// Tool invocation identifier.
    pub tool_call_id: String,
    /// Allowlisted tool name.
    pub name: String,
    /// Execution status (`"started" | "completed" | "failed"`).
    pub status: String,
    /// Concise summary of arguments or result.
    pub summary: String,
}

/// SSE `delta` payload carrying incremental assistant text chunks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SseDeltaEvent {
    /// Assistant message identifier.
    pub message_id: String,
    /// Text chunk to append in order.
    pub text: String,
}

/// SSE `proposal_card` payload carrying a persisted proposal card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SseProposalCardEvent {
    /// Assistant message identifier.
    pub message_id: String,
    /// Persisted real proposal record matching `ProposalResponse`.
    pub proposal: ProposalCardDto,
}

/// SSE `form_cue` payload with server-constructed `YouTube` search deep link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SseFormCueEvent {
    /// Assistant message identifier.
    pub message_id: String,
    /// Exercise or drill name.
    pub exercise: String,
    /// Actionable form cues.
    pub cues: Vec<String>,
    /// Safe `https://www.youtube.com/results?search_query=...` URL.
    pub youtube_search_url: String,
}

/// SSE `done` payload emitted after persisting the assistant message and usage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SseDoneEvent {
    /// Conversation identifier.
    pub conversation_id: String,
    /// Persisted assistant message identifier.
    pub assistant_message_id: String,
    /// Completion finish reason (e.g., `"stop"`).
    pub finish_reason: String,
    /// Result of Layer 2 plan safety verification (defaults to `true` when no proposal created).
    pub safety_verified: bool,
    /// Aggregated usage breakdown for the turn.
    pub usage: MessageUsageDto,
}

/// SSE `error` payload emitted when streaming fails after HTTP headers are sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SseErrorEvent {
    /// Stable machine-readable error code.
    pub code: String,
    /// Safe user-facing error message.
    pub message: String,
    /// Request correlation identifier.
    pub correlation_id: String,
    /// Whether the client should offer retry.
    pub retryable: bool,
}

/// Discriminated union of all seven SSE frames defined in `api_contracts.md` §10.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CoachStreamEvent {
    /// Always first frame after user persistence and intent routing.
    Meta(SseMetaEvent),
    /// Scoped tool execution start/completion/failure update.
    ToolCall(SseToolCallEvent),
    /// Incremental assistant text chunk.
    Delta(SseDeltaEvent),
    /// Persisted inline proposal confirmation card.
    ProposalCard(Box<SseProposalCardEvent>),
    /// Structured biomechanical form cue card with safe `YouTube` search URL.
    FormCue(SseFormCueEvent),
    /// Terminal success frame.
    Done(SseDoneEvent),
    /// Terminal failure frame after headers were already flushed.
    Error(SseErrorEvent),
}

impl CoachStreamEvent {
    /// Returns the exact SSE `event:` name specified by `api_contracts.md` §10.
    #[must_use]
    pub const fn event_name(&self) -> &'static str {
        match self {
            Self::Meta(_) => "meta",
            Self::ToolCall(_) => "tool_call",
            Self::Delta(_) => "delta",
            Self::ProposalCard(_) => "proposal_card",
            Self::FormCue(_) => "form_cue",
            Self::Done(_) => "done",
            Self::Error(_) => "error",
        }
    }

    /// Encodes this frame as an Axum SSE [`Event`] with single-line JSON `data:`.
    ///
    /// # Errors
    /// Returns [`CoachError::Internal`] if JSON serialization unexpectedly fails.
    pub fn to_sse_event(&self) -> Result<Event, CoachError> {
        let json = match self {
            Self::Meta(p) => serde_json::to_string(p),
            Self::ToolCall(p) => serde_json::to_string(p),
            Self::Delta(p) => serde_json::to_string(p),
            Self::ProposalCard(p) => serde_json::to_string(p),
            Self::FormCue(p) => serde_json::to_string(p),
            Self::Done(p) => serde_json::to_string(p),
            Self::Error(p) => serde_json::to_string(p),
        }
        .map_err(|err| {
            CoachError::Internal(anyhow::anyhow!("failed to encode SSE frame: {err}"))
        })?;
        Ok(Event::default().event(self.event_name()).data(json))
    }
}

/// Stored conversation metadata matching `db_contracts.md` §2.13 plus optional links from §10.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationRecord {
    /// Conversation identifier.
    pub id: ConversationId,
    /// Conversation title (`1..=120` chars).
    pub title: String,
    /// Optional linked/escalated proposal identifier.
    pub proposal_id: Option<ProposalId>,
    /// Optional primary plan identifier.
    pub plan_id: Option<PlanId>,
    /// Soft-archive flag.
    pub archived: bool,
    /// Stored message count.
    pub message_count: i64,
    /// Monotonic turn sequence counter (`0` before first message).
    pub last_sequence: i64,
    /// Sort key matching `db_contracts.md` §2.13 (`last_message_at`).
    pub last_message_at: DateTime<Utc>,
    /// Latest classified intent wire string.
    pub last_intent: Option<String>,
    /// Preview snippet of the latest message.
    pub last_message_preview: Option<String>,
    /// Active plan identifiers referenced by this conversation.
    pub active_plan_ids: Vec<String>,
    /// Cumulative input token count.
    pub total_input_tokens: i64,
    /// Cumulative output token count.
    pub total_output_tokens: i64,
    /// Cumulative estimated cost in micro-USD.
    pub total_cost_micro_usd: i64,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

impl From<&ConversationRecord> for ConversationSummaryDto {
    fn from(rec: &ConversationRecord) -> Self {
        Self {
            conversation_id: rec.id.as_str().to_owned(),
            title: rec.title.clone(),
            proposal_id: rec.proposal_id.as_ref().map(|p| p.as_str().to_owned()),
            plan_id: rec.plan_id.as_ref().map(|p| p.as_str().to_owned()),
            message_count: rec.message_count,
            last_message_preview: rec.last_message_preview.clone(),
            created_at: rec.created_at,
            updated_at: rec.updated_at,
        }
    }
}

/// Persisted tool invocation summary matching `db_contracts.md` §2.13.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredToolCallSummary {
    /// Tool call identifier.
    pub tool_call_id: String,
    /// Allowlisted tool name.
    pub tool_name: String,
    /// Execution status (`"ok"` or `"error"`).
    pub status: String,
    /// Execution duration in milliseconds.
    pub latency_ms: i64,
    /// Concise sanitized summary of arguments.
    pub args_summary: String,
    /// Concise sanitized summary of result.
    pub result_summary: String,
}

/// Persisted embedded card discriminated by `kind` matching `db_contracts.md` §2.13.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredEmbeddedCard {
    /// Embedded inline proposal card snapshot.
    ProposalCard {
        /// Referenced proposal identifier.
        proposal_id: String,
        /// Short proposal headline.
        headline: String,
        /// Proposal lifecycle status string.
        status: String,
        /// Concise diff summary string.
        diff_summary: String,
        /// Serialized [`ProposalCardDto`] JSON for faithful transcript reload.
        proposal_json: Option<String>,
    },
    /// Embedded biomechanical form cue card with validated `YouTube` search URL.
    FormCueCard {
        /// Exercise or drill name.
        exercise_name: String,
        /// Actionable form checkpoints.
        cues: Vec<String>,
        /// Validated safe `YouTube` search URL.
        youtube_search_url: String,
    },
}

/// Persisted token/cost breakdown stored on assistant messages (`db_contracts.md` §2.13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredMessageUsage {
    /// Total input tokens.
    pub input_tokens: i64,
    /// Total output tokens.
    pub output_tokens: i64,
    /// Number of Layer 2 Jev calls made during the turn.
    pub jev_calls: i64,
    /// Estimated total cost in micro-USD.
    pub estimated_cost_micro_usd: i64,
}

/// Stored coach message document matching `db_contracts.md` §2.13.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRecord {
    /// Message identifier.
    pub id: MessageId,
    /// Parent conversation identifier.
    pub conversation_id: ConversationId,
    /// Monotonic sequence assigned atomically on write (`1, 2, 3...`).
    pub sequence: i64,
    /// Author role.
    pub role: MessageRole,
    /// Plain/Markdown message text (capped at `32_768` chars).
    pub content: String,
    /// Optional routed wire intent.
    pub intent: Option<String>,
    /// Optional LLM provider identifier.
    pub provider: Option<String>,
    /// Optional exact LLM model identifier.
    pub model: Option<String>,
    /// Optional decision layer label.
    pub decision_layer: Option<String>,
    /// Bounded tool call summaries (max 16).
    pub tool_calls_summary: Vec<StoredToolCallSummary>,
    /// Bounded embedded cards (max 10).
    pub embedded_cards: Vec<StoredEmbeddedCard>,
    /// Optional token/cost accounting breakdown.
    pub usage: Option<StoredMessageUsage>,
    /// Correlation identifier linking to Cloud Logging / Trace.
    pub correlation_id: String,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Input payload passed to [`crate::features::coach::repo::CoachRepo::append_message`].
///
/// The repository assigns `sequence = last_sequence + 1` atomically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppendMessageInput {
    /// Caller-generated message identifier.
    pub id: MessageId,
    /// Author role.
    pub role: MessageRole,
    /// Bounded plain/Markdown message text.
    pub content: String,
    /// Optional routed wire intent.
    pub intent: Option<String>,
    /// Optional LLM provider identifier.
    pub provider: Option<String>,
    /// Optional model identifier.
    pub model: Option<String>,
    /// Optional decision layer attribution.
    pub decision_layer: Option<String>,
    /// Bounded tool call summaries (max 16).
    pub tool_calls_summary: Vec<StoredToolCallSummary>,
    /// Bounded embedded cards (max 10).
    pub embedded_cards: Vec<StoredEmbeddedCard>,
    /// Optional token/cost accounting breakdown.
    pub usage: Option<StoredMessageUsage>,
    /// Request correlation identifier.
    pub correlation_id: String,
    /// Timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Optional precomputed single-line preview for conversation summary.
    pub last_message_preview: Option<String>,
}

/// Atomic integer counter increments applied to `/users/{uid}/usage_monthly/{YYYY-MM}`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UsageDelta {
    /// Optional allowlisted provider key (`"gemini"`, `"openrouter"`, `"typesafe_jev"`, `"mock"`).
    pub provider: Option<String>,
    /// Layer 3 LLM request increment.
    pub llm_requests: i64,
    /// Layer 3 LLM input token increment.
    pub llm_input_tokens: i64,
    /// Layer 3 LLM output token increment.
    pub llm_output_tokens: i64,
    /// Layer 3 LLM cost increment in micro-USD.
    pub llm_cost_micro_usd: i64,
    /// Layer 2 Jev request increment.
    pub jev_requests: i64,
    /// Layer 2 Jev input token increment.
    pub jev_input_tokens: i64,
    /// Layer 2 Jev output token increment.
    pub jev_output_tokens: i64,
    /// Layer 2 Jev cost increment in micro-USD.
    pub jev_cost_micro_usd: i64,
    /// Manual sync counter increment.
    pub sync_manual_count: i64,
    /// Cron sync counter increment.
    pub sync_cron_count: i64,
    /// External provider request counter increment.
    pub sync_provider_requests: i64,
    /// FIT files parsed increment.
    pub fit_files_parsed: i64,
    /// Proposals generated increment.
    pub proposals_generated: i64,
}

impl UsageDelta {
    /// Constructs a delta representing Layer 3 LLM consumption.
    #[must_use]
    pub fn for_llm(
        provider: impl Into<String>,
        requests: i64,
        input_tokens: i64,
        output_tokens: i64,
        cost_micro_usd: i64,
    ) -> Self {
        Self {
            provider: Some(provider.into()),
            llm_requests: requests,
            llm_input_tokens: input_tokens,
            llm_output_tokens: output_tokens,
            llm_cost_micro_usd: cost_micro_usd,
            ..Self::default()
        }
    }

    /// Constructs a delta representing Layer 2 Jev System One consumption.
    #[must_use]
    pub fn for_jev(
        requests: i64,
        input_tokens: i64,
        output_tokens: i64,
        cost_micro_usd: i64,
    ) -> Self {
        Self {
            provider: Some("typesafe_jev".to_owned()),
            jev_requests: requests,
            jev_input_tokens: input_tokens,
            jev_output_tokens: output_tokens,
            jev_cost_micro_usd: cost_micro_usd,
            ..Self::default()
        }
    }
}

/// Athlete context fetched strictly for `uid` prior to prompt construction and AI resolution.
#[derive(Debug, Clone, PartialEq)]
pub struct CoachUserContext {
    /// Coach tone preference.
    pub persona: CoachPersona,
    /// Recovery adaptation sensitivity.
    pub recovery_sensitivity: RecoverySensitivity,
    /// Athlete IANA timezone name (defaults to `"UTC"` if invalid).
    pub timezone: String,
    /// Preferred LLM provider (`"auto"`, `"gemini"`, or `"openrouter"`).
    pub llm_provider_preference: switchback_domain::LlmProviderPreference,
    /// Optional explicit LLM model override.
    pub llm_model_override: Option<String>,
    /// Optional concise readiness snapshot summary.
    pub readiness_summary: Option<String>,
    /// Optional concise active plans summary.
    pub active_plans_summary: Option<String>,
    /// Active life events as `(kind_label, untrusted_text)` tuples.
    pub active_life_events: Vec<(String, String)>,
    /// Optional athlete notes or synced descriptions.
    pub athlete_notes: Option<String>,
    /// Current chronic training load (used for plan safety verification).
    pub athlete_ctl: f64,
    /// Current acute training load (used for plan safety verification).
    pub athlete_atl: f64,
    /// Prior weekly load baseline (used for plan safety verification).
    pub prior_weekly_load: f64,
}

impl Default for CoachUserContext {
    fn default() -> Self {
        Self {
            persona: CoachPersona::PragmaticAlpine,
            recovery_sensitivity: RecoverySensitivity::Balanced,
            timezone: "UTC".to_owned(),
            llm_provider_preference: switchback_domain::LlmProviderPreference::Auto,
            llm_model_override: None,
            readiness_summary: None,
            active_plans_summary: None,
            active_life_events: Vec::new(),
            athlete_notes: None,
            athlete_ctl: 45.0,
            athlete_atl: 45.0,
            prior_weekly_load: 300.0,
        }
    }
}

/// Structured diff mutation proposed by an AI coach tool call.
#[derive(Debug, Clone, PartialEq)]
pub struct ProposalDiffInput {
    /// Allowlisted diff operation.
    pub operation: ProposalDiffOp,
    /// Target plan identifier.
    pub plan_id: PlanId,
    /// Optional target session identifier.
    pub session_id: Option<WorkoutId>,
    /// Optional target local date (`YYYY-MM-DD`).
    pub target_date: Option<String>,
    /// Optional session title.
    pub title: Option<String>,
    /// Optional workout intensity.
    pub intensity: Option<WorkoutIntensity>,
    /// Optional duration in minutes.
    pub planned_duration_min: Option<u32>,
    /// Optional load (TSS).
    pub planned_load: Option<f64>,
    /// Human-readable summary of the change.
    pub summary: String,
}

/// New plan draft details when a coach turn invokes `propose_new_plan`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPlanProposalInput {
    /// Proposed plan title.
    pub title: String,
    /// Plan archetype (`date_bound` or `ongoing`).
    pub kind: PlanKind,
    /// Conflict priority (`primary` or `supporting`).
    pub priority: PlanPriority,
    /// Covered sport categories.
    pub sports: Vec<SportCategory>,
    /// Proposed start local date (`YYYY-MM-DD`).
    pub start_date: String,
    /// Proposed target date (`YYYY-MM-DD`) when `kind == DateBound`.
    pub target_date: Option<String>,
    /// Optional weekly hours target.
    pub weekly_target_hours: Option<f64>,
    /// Optional weekly load (TSS) target.
    pub weekly_target_load: Option<f64>,
}

/// Structured proposal creation payload delegated to [`crate::features::coach::repo::CoachToolsPort::create_proposal`].
#[derive(Debug, Clone, PartialEq)]
pub struct CreateProposalToolInput {
    /// Originating conversation identifier.
    pub conversation_id: ConversationId,
    /// Short card headline.
    pub title: String,
    /// Concrete data-backed situational brief.
    pub situational_brief: String,
    /// Trade-off rationale.
    pub rationale: String,
    /// Recommended triage action.
    pub recommended_action: RecommendedAction,
    /// Decision layer attribution.
    pub decision_layer: DecisionLayer,
    /// Diff operations (for `propose_schedule_adjustment`).
    pub diffs: Vec<ProposalDiffInput>,
    /// Optional new plan draft (for `propose_new_plan`).
    pub new_plan: Option<NewPlanProposalInput>,
}

/// Outcome returned when accepting a proposal through `CoachToolsPort`.
#[derive(Debug, Clone, PartialEq)]
pub struct AcceptProposalOutcome {
    /// Updated proposal card (`status: "accepted"`).
    pub proposal: ProposalCardDto,
    /// Updated plan identifiers.
    pub updated_plan_ids: Vec<String>,
    /// Updated session identifiers.
    pub updated_session_ids: Vec<String>,
}

fn derive_severity(
    overtraining_risk: f64,
    schedule_conflict: f64,
    action: RecommendedAction,
) -> &'static str {
    if overtraining_risk >= 0.75 || matches!(action, RecommendedAction::SwapRest) {
        "critical"
    } else if overtraining_risk >= 0.4
        || schedule_conflict >= 0.4
        || matches!(
            action,
            RecommendedAction::DowngradeToday | RecommendedAction::RestructureWeek
        )
    {
        "caution"
    } else {
        "info"
    }
}

pub(crate) fn enum_to_wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}
