import { z } from 'zod';

/** Lifecycle state of an adaptive training proposal. */
export const ProposalStatusSchema = z.enum([
  'pending',
  'accepted',
  'dismissed',
  'escalated',
  'superseded',
  'expired',
]);
export type ProposalStatus = z.infer<typeof ProposalStatusSchema>;

/** Status filter tabs rendered in `ProposalsView`. */
export type ProposalFilterStatus = 'pending' | 'accepted' | 'dismissed' | 'all';

/** Trigger source that created a proposal. */
export const ProposalTriggerSchema = z.enum(['sync', 'life_event', 'coach', 'manual']);
export type ProposalTrigger = z.infer<typeof ProposalTriggerSchema>;

/** Visual severity classification for proposal callouts. */
export const ProposalSeveritySchema = z.enum(['info', 'caution', 'rest']);
export type ProposalSeverity = z.infer<typeof ProposalSeveritySchema>;

/** Layer 2 triage recommended action. */
export const RecommendedActionSchema = z.enum([
  'keep_plan',
  'downgrade_today',
  'swap_rest',
  'restructure_week',
]);
export type RecommendedAction = z.infer<typeof RecommendedActionSchema>;

/** Intelligence layer that originated the triage decision. */
export const DecisionLayerSchema = z.enum(['deterministic', 'jev', 'llm_fallback', 'mock']);
export type DecisionLayer = z.infer<typeof DecisionLayerSchema>;

/** Allowlisted atomic mutation operation inside a proposal diff. */
export const ProposalDiffOpSchema = z.enum([
  'modify_session',
  'move_session',
  'skip_session',
  'add_session',
  'scale_load',
]);
export type ProposalDiffOp = z.infer<typeof ProposalDiffOpSchema>;

/** Plan priority tag carried on each proposal diff item. */
export const ProposalPlanPrioritySchema = z.enum(['primary', 'supporting']);
export type ProposalPlanPriority = z.infer<typeof ProposalPlanPrioritySchema>;

const IsoDateSchema = z.string().regex(/^\d{4}-\d{2}-\d{2}$/, 'Expected YYYY-MM-DD');

/** Planned session intensity classification matching backend `WorkoutIntensity`. */
export const ProposalSessionIntensitySchema = z.enum([
  'recovery',
  'easy',
  'moderate',
  'tempo',
  'threshold',
  'vo2_max',
  'strength',
]);
export type ProposalSessionIntensity = z.infer<typeof ProposalSessionIntensitySchema>;

/** Before/after workout snapshot inside a proposal diff operation. */
export const ProposalSessionSnapshotSchema = z.object({
  date: IsoDateSchema.nullish(),
  title: z.string().min(1).nullish(),
  intensity: ProposalSessionIntensitySchema.nullish(),
  planned_duration_min: z.number().int().nonnegative().nullish(),
  planned_load: z.number().nonnegative().nullish(),
});
export type ProposalSessionSnapshot = z.infer<typeof ProposalSessionSnapshotSchema>;

/** Single atomic diff operation inside a proposal. */
export const ProposalDiffSchema = z.object({
  diff_id: z.string().min(1),
  operation: ProposalDiffOpSchema,
  plan_id: z.string().min(1),
  plan_priority: ProposalPlanPrioritySchema,
  session_id: z.string().min(1).nullable().optional(),
  before: ProposalSessionSnapshotSchema.nullable(),
  after: ProposalSessionSnapshotSchema.nullable(),
});
export type ProposalDiff = z.infer<typeof ProposalDiffSchema>;

/** Triage probability & confidence vector from Layer 2 (Jev / fallback). */
export const ProposalRiskScoresSchema = z.object({
  overtraining_risk: z.number().min(0).max(1),
  missed_key_session: z.number().min(0).max(1),
  schedule_conflict: z.number().min(0).max(1),
  confidence: z.number().min(0).max(1),
});
export type ProposalRiskScores = z.infer<typeof ProposalRiskScoresSchema>;

/** Full adaptive proposal payload (`GET /api/v1/proposals/{proposal_id}`). */
export const ProposalResponseSchema = z.object({
  proposal_id: z.string().min(1),
  status: ProposalStatusSchema,
  trigger: ProposalTriggerSchema,
  severity: ProposalSeveritySchema,
  title: z.string().min(1),
  situational_brief: z.string().min(1),
  rationale: z.string().min(1),
  recommended_action: RecommendedActionSchema,
  decision_layer: DecisionLayerSchema,
  risk_scores: ProposalRiskScoresSchema,
  affected_plan_ids: z.array(z.string().min(1)),
  diffs: z.array(ProposalDiffSchema),
  escalated_conversation_id: z.string().nullable(),
  decision_note: z.string().nullable(),
  decided_at: z.string().nullable(),
  expires_at: z.string().min(1),
  created_at: z.string().min(1),
  updated_at: z.string().min(1),
});
export type ProposalResponse = z.infer<typeof ProposalResponseSchema>;

/** Paginated proposal list envelope (`GET /api/v1/proposals`). */
export const ProposalListResponseSchema = z.object({
  items: z.array(ProposalResponseSchema),
  next_cursor: z.string().nullable(),
  has_more: z.boolean(),
  total_count: z.number().int().nonnegative().nullable(),
});
export type ProposalListResponse = z.infer<typeof ProposalListResponseSchema>;

/** Query parameters for `GET /api/v1/proposals`. */
export interface ListProposalsQuery {
  readonly status?: ProposalStatus | undefined;
  readonly plan_id?: string | undefined;
  readonly limit?: number | undefined;
  readonly cursor?: string | undefined;
}

/** Optional note payload when accepting a proposal (`POST /api/v1/proposals/{id}/accept`). */
export const AcceptProposalRequestSchema = z.object({
  note: z.string().trim().max(500).optional(),
});
export type AcceptProposalRequest = z.infer<typeof AcceptProposalRequestSchema>;

/** Atomic accept response (`POST /api/v1/proposals/{id}/accept`). */
export const AcceptProposalResponseSchema = z.object({
  proposal: ProposalResponseSchema,
  updated_plan_ids: z.array(z.string().min(1)),
  updated_session_ids: z.array(z.string().min(1)),
});
export type AcceptProposalResponse = z.infer<typeof AcceptProposalResponseSchema>;

/** Optional reason payload when dismissing a proposal (`POST /api/v1/proposals/{id}/dismiss`). */
export const DismissProposalRequestSchema = z.object({
  reason: z.string().trim().max(500).optional(),
});
export type DismissProposalRequest = z.infer<typeof DismissProposalRequestSchema>;

/** Optional initial question when escalating a proposal to AI Coach. */
export const EscalateProposalRequestSchema = z.object({
  message: z.string().trim().max(2000).optional(),
});
export type EscalateProposalRequest = z.infer<typeof EscalateProposalRequestSchema>;

/** Escalation response linking proposal to a seeded AI Coach conversation. */
export const EscalateProposalResponseSchema = z.object({
  proposal: ProposalResponseSchema,
  conversation_id: z.string().min(1),
});
export type EscalateProposalResponse = z.infer<typeof EscalateProposalResponseSchema>;
