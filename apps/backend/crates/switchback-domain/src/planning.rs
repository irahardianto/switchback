//! Training plans, workouts, life events, proposals, sync jobs, coach, and usage types.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::enums::{
    DecisionLayer, LifeEventKind, LifeEventSeverity, MessageRole, PlanKind, PlanPhase,
    PlanPriority, PlanStatus, ProposalDiffOp, ProposalStatus, ProposalTrigger, RecommendedAction,
    SportCategory, SyncStatus, SyncTrigger, WorkoutIntensity, WorkoutStatus, WorkoutType,
};
use crate::ids::{
    ActivityId, ConversationId, LifeEventId, MessageId, PlanId, ProposalId, SyncJobId, WorkoutId,
};

/// Quantifiable goal target for a training plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalMetric {
    /// Metric discriminator (e.g., `"race_time_sec"`, `"ftp_watts"`).
    pub metric_type: String,
    /// Optional race distance label (e.g., `"Half Marathon"`).
    pub distance_label: Option<String>,
    /// Numeric goal value.
    pub target_value: f64,
    /// Unit string (e.g., `"sec"`, `"W"`).
    pub unit: String,
}

/// Parallel training plan aggregate stored at `/users/{uid}/plans/{planId}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrainingPlan {
    /// Plan identifier.
    pub id: PlanId,
    /// Plan title.
    pub title: String,
    /// Detailed notes or rationale.
    pub description: String,
    /// Plan duration archetype (`date_bound` or `ongoing`).
    pub kind: PlanKind,
    /// Adaptation conflict priority (`primary` or `supporting`).
    pub priority: PlanPriority,
    /// Lifecycle status.
    pub status: PlanStatus,
    /// Covered sport categories.
    pub sports: Vec<SportCategory>,
    /// Start local date.
    pub start_date: NaiveDate,
    /// Target race/goal date (required for `date_bound`, `None` for `ongoing`).
    pub target_date: Option<NaiveDate>,
    /// Optional goal metric.
    pub goal_metric: Option<GoalMetric>,
    /// Target weekly duration in hours.
    pub weekly_target_hours: Option<f64>,
    /// Target weekly load (TSS).
    pub weekly_target_load: Option<f64>,
    /// Current periodization phase.
    pub current_phase: PlanPhase,
    /// Progress percentage (`0.0..=100.0`).
    pub progress_pct: f64,
    /// Plan creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Plan update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Scheduled workout session stored at `/users/{uid}/workouts/{workoutId}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedWorkout {
    /// Workout identifier.
    pub id: WorkoutId,
    /// Owning plan identifier.
    pub plan_id: PlanId,
    /// Mirrored priority of the owning plan (avoids N+1 lookups).
    pub plan_priority: PlanPriority,
    /// Scheduled local calendar date.
    pub date: NaiveDate,
    /// Display ordering within the day.
    pub sort_order: i64,
    /// Session title.
    pub title: String,
    /// Session prescription details.
    pub description: String,
    /// Sport category.
    pub sport_category: SportCategory,
    /// Workout archetype.
    pub workout_type: WorkoutType,
    /// Intensity level.
    pub intensity: WorkoutIntensity,
    /// Execution status.
    pub status: WorkoutStatus,
    /// Prescribed duration (seconds).
    pub planned_duration_sec: i64,
    /// Prescribed distance (meters).
    pub planned_distance_m: Option<f64>,
    /// Prescribed training load (TSS).
    pub planned_tss: f64,
    /// Linked completed activity identifier.
    pub matched_activity_id: Option<ActivityId>,
    /// Actual duration copied from matched activity (seconds).
    pub actual_duration_sec: Option<i64>,
    /// Actual load copied from matched activity (TSS).
    pub actual_tss: Option<f64>,
    /// Adherence score (`0.0..=1.0`).
    pub adherence_score: Option<f64>,
    /// Proposal that last altered this workout, if any.
    pub modified_by_proposal_id: Option<ProposalId>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// User-logged life event context stored at `/users/{uid}/life_events/{eventId}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifeEvent {
    /// Event identifier.
    pub id: LifeEventId,
    /// Life event category.
    pub kind: LifeEventKind,
    /// Short event title.
    pub title: String,
    /// Start local date (inclusive).
    pub start_date: NaiveDate,
    /// End local date (inclusive; equals `start_date` for single-day events).
    pub end_date: NaiveDate,
    /// Expected recovery impact severity.
    pub severity: LifeEventSeverity,
    /// Context notes passed to Layer 2/3 intelligence.
    pub notes: String,
    /// Structured impact tags for triage.
    pub impact_tags: Vec<String>,
    /// Soft-delete active flag.
    pub active: bool,
    /// Optional proposal triggered by this event.
    pub triggered_proposal_id: Option<ProposalId>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Structured mutation inside an adaptive proposal diff.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalDiff {
    /// Diff item identifier.
    pub diff_id: String,
    /// Allowlisted mutation operation.
    pub operation: ProposalDiffOp,
    /// Target plan identifier.
    pub plan_id: PlanId,
    /// Target plan priority at creation time.
    pub plan_priority: PlanPriority,
    /// Optional target session identifier.
    pub session_id: Option<WorkoutId>,
    /// Optional snapshot of previous values (JSON value).
    pub before: Option<String>,
    /// Optional snapshot of proposed values (JSON value).
    pub after: Option<String>,
    /// Human-readable summary of the change.
    pub summary: String,
}

/// Adaptive plan proposal stored at `/users/{uid}/proposals/{proposalId}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// Proposal identifier.
    pub id: ProposalId,
    /// Lifecycle state.
    pub status: ProposalStatus,
    /// Triggering event source.
    pub trigger: ProposalTrigger,
    /// Decision layer that generated the proposal.
    pub decision_layer: DecisionLayer,
    /// Recommended triage action.
    pub recommended_action: RecommendedAction,
    /// Crisp proposal title/headline.
    pub title: String,
    /// Concrete data-backed situational brief.
    pub situational_brief: String,
    /// Rationale explaining plan trade-offs.
    pub rationale: String,
    /// Overtraining risk probability (`0.0..=1.0`).
    pub overtraining_risk: f64,
    /// Missed key session risk probability (`0.0..=1.0`).
    pub missed_key_session: f64,
    /// Schedule conflict probability (`0.0..=1.0`).
    pub schedule_conflict: f64,
    /// Triage confidence (`0.0..=1.0`).
    pub confidence: f64,
    /// Plans affected by this proposal.
    pub affected_plan_ids: Vec<PlanId>,
    /// Atomic allowlisted diff operations.
    pub diffs: Vec<ProposalDiff>,
    /// Optional originating sync job identifier.
    pub sync_job_id: Option<SyncJobId>,
    /// Optional originating life event identifier.
    pub life_event_id: Option<LifeEventId>,
    /// Optional coach conversation identifier if escalated or coach-originated.
    pub conversation_id: Option<ConversationId>,
    /// Idempotency token protecting creation and acceptance replay.
    pub idempotency_token: String,
    /// Optional user note or dismiss reason.
    pub decision_note: Option<String>,
    /// Resolution timestamp (UTC).
    pub decided_at: Option<DateTime<Utc>>,
    /// Expiration timestamp (UTC).
    pub expires_at: DateTime<Utc>,
    /// Optimistic revision number.
    pub version: i64,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Counts recorded during a sync job run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SyncCounts {
    /// Wellness days inserted or updated.
    pub wellness_days_upserted: i64,
    /// Activities inserted or updated.
    pub activities_upserted: i64,
    /// FIT stream archives parsed.
    pub streams_parsed: i64,
    /// Benchmarks updated.
    pub benchmarks_updated: i64,
    /// Proposals generated.
    pub proposals_created: i64,
}

/// Sync job audit record stored at `/users/{uid}/sync_jobs/{jobId}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncJob {
    /// Job identifier.
    pub id: SyncJobId,
    /// Initiation trigger.
    pub trigger: SyncTrigger,
    /// Synced provider identifier string.
    pub provider: String,
    /// Execution status.
    pub status: SyncStatus,
    /// Job start timestamp (UTC).
    pub started_at: DateTime<Utc>,
    /// Job completion timestamp (UTC).
    pub completed_at: Option<DateTime<Utc>>,
    /// Execution duration (ms).
    pub duration_ms: Option<i64>,
    /// Sync window start date.
    pub start_date: NaiveDate,
    /// Sync window end date.
    pub end_date: NaiveDate,
    /// Execution counters.
    pub counts: SyncCounts,
    /// Non-fatal warnings.
    pub warnings: Vec<String>,
    /// Sanitized error summary (zero secrets).
    pub error_message: Option<String>,
    /// Request correlation identifier.
    pub correlation_id: String,
}

/// AI coach conversation metadata stored at `/users/{uid}/coach_conversations/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachConversation {
    /// Conversation identifier.
    pub id: ConversationId,
    /// Conversation title.
    pub title: String,
    /// Optional escalated proposal identifier.
    pub proposal_id: Option<ProposalId>,
    /// Optional primary plan context identifier.
    pub plan_id: Option<PlanId>,
    /// Soft-archive flag.
    pub archived: bool,
    /// Number of stored messages.
    pub message_count: i64,
    /// Monotonic turn sequence counter.
    pub last_sequence: i64,
    /// Optional preview snippet of the latest message.
    pub last_message_preview: Option<String>,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}

/// Single coach conversation message stored under `messages/{messageId}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachMessage {
    /// Message identifier.
    pub id: MessageId,
    /// Owning conversation identifier.
    pub conversation_id: ConversationId,
    /// Monotonic order within the conversation.
    pub sequence: i64,
    /// Message author role.
    pub role: MessageRole,
    /// Plain/Markdown message content (never raw HTML).
    pub content: String,
    /// Optional Jev-classified intent.
    pub intent: Option<String>,
    /// Optional LLM provider name.
    pub provider: Option<String>,
    /// Optional model identifier.
    pub model: Option<String>,
    /// Optional input token count.
    pub input_tokens: Option<i64>,
    /// Optional output token count.
    pub output_tokens: Option<i64>,
    /// Request correlation identifier.
    pub correlation_id: String,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
}

/// Monthly server-side AI and sync usage aggregate stored in integer micro-USD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageMonthly {
    /// Billing month (`YYYY-MM`, UTC).
    pub month: String,
    /// Total Layer 3 LLM calls.
    pub llm_requests: i64,
    /// Cumulative LLM input tokens.
    pub llm_input_tokens: i64,
    /// Cumulative LLM output tokens.
    pub llm_output_tokens: i64,
    /// Cumulative LLM cost in micro-USD (`1 USD = 1_000_000 micro_usd`).
    pub llm_cost_micro_usd: i64,
    /// Total Layer 2 Jev calls.
    pub jev_requests: i64,
    /// Cumulative Jev input tokens.
    pub jev_input_tokens: i64,
    /// Cumulative Jev output tokens.
    pub jev_output_tokens: i64,
    /// Cumulative Jev cost in micro-USD.
    pub jev_cost_micro_usd: i64,
    /// Manual sync trigger count.
    pub sync_manual_count: i64,
    /// Scheduled cron sync count.
    pub sync_cron_count: i64,
    /// FIT files decoded.
    pub fit_files_parsed: i64,
    /// Proposals generated.
    pub proposals_generated: i64,
    /// Creation timestamp (UTC).
    pub created_at: DateTime<Utc>,
    /// Last update timestamp (UTC).
    pub updated_at: DateTime<Utc>,
}
