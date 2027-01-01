import { z } from 'zod';

/** Required URL prefix for server-constructed biomechanical form cue search links. */
export const YOUTUBE_SEARCH_PREFIX = 'https://www.youtube.com/results?search_query=';

const YOUTUBE_SEARCH_QUERY_PATTERN = /^(?:[A-Za-z0-9\-._~]|%[0-9A-Fa-f]{2})+$/;

/**
 * Validates that a form cue URL strictly uses HTTPS on `www.youtube.com/results?search_query=`
 * with a non-empty query containing only RFC 3986 unreserved characters (`[A-Za-z0-9\-._~]`)
 * and valid `%XX` hex escapes. Rejects `&`, `#`, whitespace, extra query parameters, and
 * non-HTTPS or arbitrary domains.
 */
export function isSafeYoutubeSearchUrl(raw: string): boolean {
  if (!raw.startsWith(YOUTUBE_SEARCH_PREFIX)) {
    return false;
  }
  const query = raw.slice(YOUTUBE_SEARCH_PREFIX.length);
  return YOUTUBE_SEARCH_QUERY_PATTERN.test(query);
}

/**
 * Returns the original URL if it passes strict YouTube search URL validation,
 * otherwise returns `null`.
 */
export function sanitizeYoutubeSearchUrl(raw: string | null | undefined): string | null {
  if (typeof raw !== 'string') {
    return null;
  }
  return isSafeYoutubeSearchUrl(raw) ? raw : null;
}

/** Decision layer that produced a triage or coaching output. */
export const DecisionLayerSchema = z.enum(['deterministic', 'jev', 'llm_fallback', 'mock']);
export type DecisionLayer = z.infer<typeof DecisionLayerSchema>;

/** Layer 2 classified intent for a coaching turn. */
export const CoachIntentSchema = z.enum([
  'general_qa',
  'explain_adjustment',
  'create_plan',
  'modify_plan',
  'form_guidance',
  'recovery_triage',
]);
export type CoachIntent = z.infer<typeof CoachIntentSchema>;

/** Author role for a persisted coach conversation message. */
export const MessageRoleSchema = z.enum(['user', 'assistant', 'system', 'tool']);
export type MessageRole = z.infer<typeof MessageRoleSchema>;

/** Execution lifecycle state of a scoped read/propose tool call. */
export const ToolCallStatusSchema = z.enum(['started', 'completed', 'failed']);
export type ToolCallStatus = z.infer<typeof ToolCallStatusSchema>;

/** Scoped tool invocation metadata attached to an assistant message. */
export const CoachToolCallSchema = z.object({
  tool_call_id: z.string().min(1),
  name: z.string().min(1),
  status: ToolCallStatusSchema,
  summary: z.string().nullable().optional(),
});
export type CoachToolCall = z.infer<typeof CoachToolCallSchema>;

/** Biomechanical form cue block with server-constructed YouTube search deep link. */
export const CoachFormCueSchema = z.object({
  exercise: z.string().min(1),
  cues: z.array(z.string()),
  youtube_search_url: z.string(),
});
export type CoachFormCue = z.infer<typeof CoachFormCueSchema>;

/** Token & provider accounting metadata attached to an assistant reply. */
export const CoachUsageSchema = z.object({
  provider: z.string(),
  model: z.string(),
  decision_layer: DecisionLayerSchema,
  intent: CoachIntentSchema,
  input_tokens: z.number().int().nonnegative(),
  output_tokens: z.number().int().nonnegative(),
  estimated_cost_usd: z.number().nonnegative(),
});
export type CoachUsage = z.infer<typeof CoachUsageSchema>;

/** Lifecycle status of an adaptive plan proposal. */
export const ProposalStatusSchema = z.enum([
  'pending',
  'accepted',
  'dismissed',
  'escalated',
  'superseded',
  'expired',
]);
export type ProposalStatus = z.infer<typeof ProposalStatusSchema>;

/** Origin trigger that created an adaptive proposal. */
export const ProposalTriggerSchema = z.enum(['sync', 'life_event', 'coach', 'manual']);
export type ProposalTrigger = z.infer<typeof ProposalTriggerSchema>;

/** Recommended triage action for an adaptive proposal. */
export const RecommendedActionSchema = z.enum([
  'keep_plan',
  'downgrade_today',
  'swap_rest',
  'restructure_week',
]);
export type RecommendedAction = z.infer<typeof RecommendedActionSchema>;

/** Priority tier of the plan targeted by a proposal diff. */
export const PlanPrioritySchema = z.enum(['primary', 'supporting']);
export type PlanPriority = z.infer<typeof PlanPrioritySchema>;

/** Allowlisted atomic mutation operation inside a proposal diff. */
export const ProposalDiffOpSchema = z.enum([
  'modify_session',
  'move_session',
  'skip_session',
  'add_session',
  'scale_load',
]);
export type ProposalDiffOp = z.infer<typeof ProposalDiffOpSchema>;

/** Snapshot of a planned session before or after a proposed diff. */
export const ProposalDiffSnapshotSchema = z
  .object({
    date: z.string().nullish(),
    title: z.string().nullish(),
    intensity: z.string().nullish(),
    planned_duration_min: z.number().nullish(),
    planned_load: z.number().nullish(),
    description: z.string().nullish(),
  })
  .loose();
export type ProposalDiffSnapshot = z.infer<typeof ProposalDiffSnapshotSchema>;

/** Structured before/after mutation inside a proposal. */
export const ProposalDiffItemSchema = z.object({
  diff_id: z.string().min(1),
  operation: ProposalDiffOpSchema,
  plan_id: z.string().min(1),
  plan_priority: PlanPrioritySchema,
  session_id: z.string().nullable().optional(),
  before: ProposalDiffSnapshotSchema.nullable().optional(),
  after: ProposalDiffSnapshotSchema.nullable().optional(),
  summary: z.string().optional(),
});
export type ProposalDiffItem = z.infer<typeof ProposalDiffItemSchema>;

/** Layer 2 triage risk & confidence probabilities. */
export const ProposalRiskScoresSchema = z.object({
  overtraining_risk: z.number(),
  missed_key_session: z.number(),
  schedule_conflict: z.number(),
  confidence: z.number(),
});
export type ProposalRiskScores = z.infer<typeof ProposalRiskScoresSchema>;

/** Full adaptive proposal payload embedded inline in Coach threads and REST responses. */
export const ProposalResponseSchema = z.object({
  proposal_id: z.string().min(1),
  status: ProposalStatusSchema,
  trigger: ProposalTriggerSchema,
  severity: z.string().optional(),
  title: z.string(),
  situational_brief: z.string(),
  rationale: z.string(),
  recommended_action: RecommendedActionSchema,
  decision_layer: DecisionLayerSchema,
  risk_scores: ProposalRiskScoresSchema,
  affected_plan_ids: z.array(z.string()),
  diffs: z.array(ProposalDiffItemSchema),
  escalated_conversation_id: z.string().nullable().optional(),
  decision_note: z.string().nullable().optional(),
  decided_at: z.string().nullable().optional(),
  expires_at: z.string(),
  created_at: z.string(),
  updated_at: z.string(),
});
export type ProposalResponse = z.infer<typeof ProposalResponseSchema>;

/** Single message inside a Coach conversation thread. */
export const CoachMessageSchema = z.object({
  message_id: z.string().min(1),
  role: MessageRoleSchema,
  content: z.string(),
  tool_calls: z.array(CoachToolCallSchema).default([]),
  proposal_cards: z.array(ProposalResponseSchema).default([]),
  form_cues: z.array(CoachFormCueSchema).default([]),
  usage: CoachUsageSchema.nullable().default(null),
  created_at: z.string(),
});
export type CoachMessage = z.infer<typeof CoachMessageSchema>;

/** Conversation summary returned by `GET /api/v1/coach/conversations`. */
export const ConversationSummarySchema = z.object({
  conversation_id: z.string().min(1),
  title: z.string(),
  proposal_id: z.string().nullable(),
  plan_id: z.string().nullable(),
  message_count: z.number().int().nonnegative(),
  last_message_preview: z.string().nullable(),
  created_at: z.string(),
  updated_at: z.string(),
});
export type ConversationSummary = z.infer<typeof ConversationSummarySchema>;

/** Cursor-paginated list of Coach conversation summaries. */
export const ConversationListResponseSchema = z.object({
  items: z.array(ConversationSummarySchema),
  next_cursor: z.string().nullable(),
  has_more: z.boolean(),
  total_count: z.number().int().nullable(),
});
export type ConversationListResponse = z.infer<typeof ConversationListResponseSchema>;

/** Full Coach conversation with ordered message history (`GET /api/v1/coach/conversations/{id}`). */
export const ConversationDetailResponseSchema = z.object({
  conversation_id: z.string().min(1),
  title: z.string(),
  proposal_id: z.string().nullable(),
  plan_id: z.string().nullable(),
  messages: z.array(CoachMessageSchema),
  created_at: z.string(),
  updated_at: z.string(),
});
export type ConversationDetailResponse = z.infer<typeof ConversationDetailResponseSchema>;

/** Request payload for creating a conversation (`POST /api/v1/coach/conversations`). */
export const CreateConversationRequestSchema = z.object({
  title: z.string().trim().min(1).max(120).nullable().optional(),
  proposal_id: z.string().min(1).nullable().optional(),
  plan_id: z.string().min(1).nullable().optional(),
});
export type CreateConversationRequest = z.infer<typeof CreateConversationRequestSchema>;

/** Request payload for renaming a conversation (`PATCH /api/v1/coach/conversations/{id}`). */
export const UpdateConversationRequestSchema = z.object({
  title: z.string().trim().min(1, 'Title cannot be empty.').max(120, 'Title max 120 characters.'),
});
export type UpdateConversationRequest = z.infer<typeof UpdateConversationRequestSchema>;

/** Request payload for streaming a user prompt (`POST /api/v1/coach/conversations/{id}/messages`). */
export const SendCoachMessageRequestSchema = z.object({
  content: z
    .string()
    .trim()
    .min(1, 'Message cannot be empty.')
    .max(4000, 'Message must be at most 4000 characters.'),
  client_message_id: z.string().min(1).max(100).optional(),
});
export type SendCoachMessageRequest = z.infer<typeof SendCoachMessageRequestSchema>;

/** Optional request body for accepting an inline Coach proposal. */
export const AcceptCoachProposalRequestSchema = z.object({
  note: z.string().trim().max(500).optional(),
});
export type AcceptCoachProposalRequest = z.infer<typeof AcceptCoachProposalRequestSchema>;

/** Response payload returned by `POST /api/v1/coach/conversations/{cid}/proposals/{pid}/accept`. */
export const AcceptCoachProposalResponseSchema = z.object({
  conversation_id: z.string().min(1),
  proposal: ProposalResponseSchema,
  updated_plan_ids: z.array(z.string()),
  updated_session_ids: z.array(z.string()),
});
export type AcceptCoachProposalResponse = z.infer<typeof AcceptCoachProposalResponseSchema>;

/** Optional request body for dismissing an inline Coach proposal. */
export const DismissCoachProposalRequestSchema = z.object({
  reason: z.string().trim().max(500).optional(),
});
export type DismissCoachProposalRequest = z.infer<typeof DismissCoachProposalRequestSchema>;

/** Response payload returned by `POST /api/v1/coach/conversations/{cid}/proposals/{pid}/dismiss`. */
export const DismissCoachProposalResponseSchema = z.object({
  conversation_id: z.string().min(1),
  proposal: ProposalResponseSchema,
});
export type DismissCoachProposalResponse = z.infer<typeof DismissCoachProposalResponseSchema>;

/* -------------------------------------------------------------------------- */
/* SSE Event Payloads & Discriminated Union (api_contracts.md §10)            */
/* -------------------------------------------------------------------------- */

/** Payload for `event: meta` (always first event on stream start). */
export const SseMetaPayloadSchema = z.object({
  conversation_id: z.string().min(1),
  user_message_id: z.string().min(1),
  assistant_message_id: z.string().min(1),
  decision_layer: DecisionLayerSchema,
  intent: CoachIntentSchema,
  provider: z.string(),
  model: z.string(),
  correlation_id: z.string(),
});
export type SseMetaPayload = z.infer<typeof SseMetaPayloadSchema>;

/** Payload for `event: tool_call`. */
export const SseToolCallPayloadSchema = CoachToolCallSchema;
export type SseToolCallPayload = z.infer<typeof SseToolCallPayloadSchema>;

/** Payload for `event: delta`. */
export const SseDeltaPayloadSchema = z.object({
  message_id: z.string().min(1),
  text: z.string(),
});
export type SseDeltaPayload = z.infer<typeof SseDeltaPayloadSchema>;

/** Payload for `event: proposal_card`. */
export const SseProposalCardPayloadSchema = z.object({
  message_id: z.string().min(1),
  proposal: ProposalResponseSchema,
});
export type SseProposalCardPayload = z.infer<typeof SseProposalCardPayloadSchema>;

/** Payload for `event: form_cue`. */
export const SseFormCuePayloadSchema = z.object({
  message_id: z.string().min(1),
  exercise: z.string().min(1),
  cues: z.array(z.string()),
  youtube_search_url: z.string(),
});
export type SseFormCuePayload = z.infer<typeof SseFormCuePayloadSchema>;

/** Payload for `event: done`. */
export const SseDonePayloadSchema = z.object({
  conversation_id: z.string().min(1),
  assistant_message_id: z.string().min(1),
  finish_reason: z.string(),
  safety_verified: z.boolean(),
  usage: CoachUsageSchema,
});
export type SseDonePayload = z.infer<typeof SseDonePayloadSchema>;

/** Payload for `event: error`. */
export const SseErrorPayloadSchema = z.object({
  code: z.string(),
  message: z.string(),
  correlation_id: z.string(),
  retryable: z.boolean(),
});
export type SseErrorPayload = z.infer<typeof SseErrorPayloadSchema>;

/** Discriminated union of all SSE events emitted by the Switchback Coach endpoint. */
export type CoachSseEvent =
  | { readonly type: 'meta'; readonly data: SseMetaPayload }
  | { readonly type: 'delta'; readonly data: SseDeltaPayload }
  | { readonly type: 'tool_call'; readonly data: SseToolCallPayload }
  | { readonly type: 'proposal_card'; readonly data: SseProposalCardPayload }
  | { readonly type: 'form_cue'; readonly data: SseFormCuePayload }
  | { readonly type: 'done'; readonly data: SseDonePayload }
  | { readonly type: 'error'; readonly data: SseErrorPayload };
