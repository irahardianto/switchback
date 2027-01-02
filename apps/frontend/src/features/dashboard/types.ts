import { z } from 'zod';

/** Sport identifier matching `api_contracts.md`. */
export const DashboardSportSchema = z.enum([
  'running',
  'cycling',
  'swimming',
  'triathlon',
  'strength',
  'other',
]);
export type DashboardSport = z.infer<typeof DashboardSportSchema>;

/** Sync job trigger source. */
export const SyncTriggerSchema = z.enum(['manual', 'cron_morning', 'cron_evening']);
export type SyncTrigger = z.infer<typeof SyncTriggerSchema>;

/** Sync job execution status. */
export const SyncJobStatusSchema = z.enum(['running', 'completed', 'partial', 'failed']);
export type SyncJobStatus = z.infer<typeof SyncJobStatusSchema>;

/** Last sync job summary embedded inside `GET /api/v1/sync/status`. */
export const SyncJobSummarySchema = z.object({
  job_id: z.string().min(1),
  trigger: SyncTriggerSchema,
  status: SyncJobStatusSchema,
  started_at: z.string().min(1),
  completed_at: z.string().nullable(),
  duration_ms: z.number().int().nullable(),
  activities_upserted: z.number().int(),
  wellness_days_upserted: z.number().int(),
  proposals_created: z.number().int(),
});
export type SyncJobSummary = z.infer<typeof SyncJobSummarySchema>;

/** Canonical lookback horizon presets (inclusive days) for historical backfill. */
export const BackfillHorizonSchema = z.union([
  z.literal(42),
  z.literal(90),
  z.literal(365),
  z.literal(1095),
  z.literal(1825),
]);
export type BackfillHorizon = z.infer<typeof BackfillHorizonSchema>;

/** Lifecycle status of an athlete's optional progressive multi-year backfill. */
export const BackfillStatusSchema = z.enum([
  'idle',
  'in_progress',
  'paused',
  'completed',
  'cancelled',
]);
export type BackfillStatus = z.infer<typeof BackfillStatusSchema>;

/** Progressive multi-year backfill progress persisted on `/users/{uid}`. */
export const BackfillStateSchema = z.object({
  horizon_days: BackfillHorizonSchema,
  status: BackfillStatusSchema,
  backfill_target_date: z.string().min(1),
  backfill_cursor_date: z.string().nullable(),
  background_assist: z.boolean(),
  chunks_completed: z.number().int().nonnegative(),
  chunks_total: z.number().int().nonnegative(),
  activities_imported: z.number().int().nonnegative(),
  wellness_days_imported: z.number().int().nonnegative(),
  earliest_synced_date: z.string().nullable(),
  updated_at: z.string().min(1),
});
export type BackfillState = z.infer<typeof BackfillStateSchema>;

/** Coverage metadata extracted from `GET /api/v1/telemetry/comparisons?years=5`. */
export const HistoryCoverageSchema = z.object({
  earliest_activity_date: z.string().nullable(),
  earliest_wellness_date: z.string().nullable(),
  total_activities: z.number().int().nonnegative(),
  total_wellness_days: z.number().int().nonnegative(),
  years_covered: z.array(z.number().int()),
});
export type HistoryCoverage = z.infer<typeof HistoryCoverageSchema>;

/** Request payload for `POST /api/v1/sync/backfill`. */
export interface ConfigureBackfillPayload {
  readonly horizon_days: BackfillHorizon;
  readonly background_assist?: boolean | undefined;
}

/** Allowed lifecycle actions for `PATCH /api/v1/sync/backfill`. */
export type BackfillAction = 'pause' | 'resume' | 'cancel';

/** Request payload for `PATCH /api/v1/sync/backfill`. */
export interface UpdateBackfillPayload {
  readonly action?: BackfillAction | undefined;
  readonly background_assist?: boolean | undefined;
}

/** Current provider sync status (`GET /api/v1/sync/status`). */
export const SyncStatusResponseSchema = z.object({
  is_running: z.boolean(),
  provider: z.string().min(1),
  provider_mode: z.string().min(1),
  provider_connected: z.boolean(),
  last_job: SyncJobSummarySchema.nullable(),
  last_successful_sync_at: z.string().nullable(),
  last_synced_date: z.string().nullable(),
  next_morning_sync_at: z.string().nullable(),
  next_evening_sync_at: z.string().nullable(),
  timezone: z.string().min(1),
  backfill: BackfillStateSchema.nullable().optional(),
});
export type SyncStatusResponse = z.infer<typeof SyncStatusResponseSchema>;

/** Manual sync execution result (`POST /api/v1/sync`). */
export const SyncJobResponseSchema = z.object({
  job_id: z.string().min(1),
  trigger: SyncTriggerSchema,
  provider: z.string().min(1),
  status: SyncJobStatusSchema,
  started_at: z.string().min(1),
  completed_at: z.string().nullable(),
  duration_ms: z.number().int().nullable(),
  date_range: z.object({
    start_date: z.string().min(1),
    end_date: z.string().min(1),
  }),
  counts: z.object({
    wellness_days_upserted: z.number().int(),
    activities_upserted: z.number().int(),
    streams_parsed: z.number().int(),
    benchmarks_updated: z.number().int(),
    proposals_created: z.number().int(),
  }),
  triage: z
    .object({
      decision_layer: z.string().min(1),
      recommended_action: z.enum(['keep_plan', 'downgrade_today', 'swap_rest', 'restructure_week']),
      overtraining_risk: z.number(),
    })
    .nullable(),
  warnings: z.array(z.string()),
  error_message: z.string().nullable(),
});
export type SyncJobResponse = z.infer<typeof SyncJobResponseSchema>;

/** Optional payload for manual or historical chunk sync trigger (`POST /api/v1/sync`). */
export interface TriggerSyncRequest {
  readonly start_date?: string | undefined;
  readonly end_date?: string | undefined;
  readonly backfill_days?: number | undefined;
  readonly include_fit_streams?: boolean | undefined;
  readonly historical_backfill?: boolean | undefined;
}

/** Plan priority tier in Switchback multi-plan hierarchy. */
export const PlanPrioritySchema = z.enum(['primary', 'supporting']);
export type PlanPriority = z.infer<typeof PlanPrioritySchema>;

/** Plan time horizon kind. */
export const PlanKindSchema = z.enum(['date_bound', 'ongoing']);
export type PlanKind = z.infer<typeof PlanKindSchema>;

/** Plan lifecycle status. */
export const PlanStatusSchema = z.enum(['active', 'paused', 'completed', 'archived']);
export type PlanStatus = z.infer<typeof PlanStatusSchema>;

/** Optional goal metric target attached to a training plan. */
export const GoalMetricSchema = z.object({
  metric_type: z.string().min(1),
  distance_label: z.string().nullable().optional(),
  target_value: z.number(),
  unit: z.string().min(1),
});
export type GoalMetric = z.infer<typeof GoalMetricSchema>;

/** Training plan summary returned by `GET /api/v1/plans`. */
export const PlanSummarySchema = z.object({
  plan_id: z.string().min(1),
  title: z.string().min(1),
  kind: PlanKindSchema,
  priority: PlanPrioritySchema,
  status: PlanStatusSchema,
  sports: z.array(DashboardSportSchema),
  start_date: z.string().min(1),
  target_date: z.string().nullable(),
  goal_metric: GoalMetricSchema.nullable(),
  weekly_target_hours: z.number().nullable(),
  weekly_target_load: z.number().nullable(),
  progress_pct: z.number(),
  adherence_pct: z.number(),
  current_phase: z.string().nullable(),
  notes: z.string().nullable().optional(),
});
export type PlanSummary = z.infer<typeof PlanSummarySchema>;

/** Active plans list response (`GET /api/v1/plans`). */
export const PlansListResponseSchema = z.object({
  items: z.array(PlanSummarySchema),
});
export type PlansListResponse = z.infer<typeof PlansListResponseSchema>;

/** Plan benchmark projection response (`GET /api/v1/plans/{plan_id}/benchmarks`). */
export const PlanBenchmarksResponseSchema = z.object({
  plan_id: z.string().min(1),
  kind: PlanKindSchema,
  computed_at: z.string().min(1),
  goal_metric: GoalMetricSchema.nullable(),
  current_projection: z.number().nullable(),
  delta_to_goal: z.number().nullable(),
  on_track: z.boolean().nullable(),
  benchmarks: z.array(
    z.object({
      label: z.string().min(1),
      value: z.number(),
      unit: z.string().min(1),
      trend_30d: z.number().nullable(),
    }),
  ),
});
export type PlanBenchmarksResponse = z.infer<typeof PlanBenchmarksResponseSchema>;

/** Planned session intensity classification. */
export const SessionIntensitySchema = z.enum([
  'recovery',
  'easy',
  'moderate',
  'tempo',
  'threshold',
  'vo2_max',
  'strength',
]);
export type SessionIntensity = z.infer<typeof SessionIntensitySchema>;

/** Planned session execution status. */
export const SessionStatusSchema = z.enum([
  'scheduled',
  'completed',
  'skipped',
  'modified',
  'rest',
]);
export type SessionStatus = z.infer<typeof SessionStatusSchema>;

/** Single planned workout inside the unified multi-plan daily schedule. */
export const ScheduleSessionSchema = z.object({
  session_id: z.string().min(1),
  plan_id: z.string().min(1),
  plan_title: z.string().min(1),
  plan_priority: PlanPrioritySchema,
  sport: DashboardSportSchema,
  title: z.string().min(1),
  intensity: SessionIntensitySchema,
  planned_duration_min: z.number(),
  planned_load: z.number(),
  status: SessionStatusSchema,
  description: z.string().nullable(),
  matched_activity_id: z.string().nullable(),
});
export type ScheduleSession = z.infer<typeof ScheduleSessionSchema>;

/** Compact activity summary embedded in a schedule day. */
export const ScheduleActivitySummarySchema = z.object({
  activity_id: z.string().min(1),
  sport: DashboardSportSchema,
  name: z.string().min(1),
  duration_min: z.number(),
  training_load: z.number().nullable(),
});
export type ScheduleActivitySummary = z.infer<typeof ScheduleActivitySummarySchema>;

/** Single day in `GET /api/v1/plans/schedule`. */
export const ScheduleDaySchema = z.object({
  date: z.string().min(1),
  readiness_score: z.number().nullable(),
  daily_budget_load: z.number(),
  planned_load: z.number(),
  completed_load: z.number(),
  has_conflict: z.boolean(),
  conflict_reason: z.string().nullable(),
  sessions: z.array(ScheduleSessionSchema),
  completed_activities: z.array(ScheduleActivitySummarySchema),
});
export type ScheduleDay = z.infer<typeof ScheduleDaySchema>;

/** Unified multi-plan schedule response (`GET /api/v1/plans/schedule`). */
export const UnifiedScheduleResponseSchema = z.object({
  start_date: z.string().min(1),
  end_date: z.string().min(1),
  weekly_budget_load: z.number(),
  weekly_planned_load: z.number(),
  weekly_completed_load: z.number(),
  days: z.array(ScheduleDaySchema),
});
export type UnifiedScheduleResponse = z.infer<typeof UnifiedScheduleResponseSchema>;

/** Adaptive proposal lifecycle status. */
export const ProposalStatusSchema = z.enum([
  'pending',
  'accepted',
  'dismissed',
  'escalated',
  'superseded',
  'expired',
]);
export type ProposalStatus = z.infer<typeof ProposalStatusSchema>;

/** Adaptive proposal severity classification. */
export const ProposalSeveritySchema = z.enum(['info', 'caution', 'rest']);
export type ProposalSeverity = z.infer<typeof ProposalSeveritySchema>;

/** Diff mutation operation type. */
export const ProposalDiffOperationSchema = z.enum([
  'modify_session',
  'move_session',
  'skip_session',
  'add_session',
  'scale_load',
]);
export type ProposalDiffOperation = z.infer<typeof ProposalDiffOperationSchema>;

/** Before/after snapshot of a session inside a proposal diff. */
export const ProposalSessionSnapshotSchema = z.object({
  date: z.string().nullish(),
  title: z.string().nullish(),
  intensity: SessionIntensitySchema.nullish(),
  planned_duration_min: z.number().nullish(),
  planned_load: z.number().nullish(),
});
export type ProposalSessionSnapshot = z.infer<typeof ProposalSessionSnapshotSchema>;

/** Individual session change proposed across Primary or Supporting plans. */
export const ProposalDiffSchema = z.object({
  diff_id: z.string().min(1),
  operation: ProposalDiffOperationSchema,
  plan_id: z.string().min(1),
  plan_priority: PlanPrioritySchema,
  session_id: z.string().min(1).nullable().optional(),
  before: ProposalSessionSnapshotSchema.nullable(),
  after: ProposalSessionSnapshotSchema.nullable(),
});
export type ProposalDiff = z.infer<typeof ProposalDiffSchema>;

/** Triage risk scores attached to a proposal. */
export const ProposalRiskScoresSchema = z.object({
  overtraining_risk: z.number(),
  missed_key_session: z.number(),
  schedule_conflict: z.number(),
  confidence: z.number(),
});
export type ProposalRiskScores = z.infer<typeof ProposalRiskScoresSchema>;

/** Adaptive training proposal (`GET /api/v1/proposals`). */
export const ProposalSchema = z.object({
  proposal_id: z.string().min(1),
  status: ProposalStatusSchema,
  trigger: z.string().min(1),
  severity: ProposalSeveritySchema,
  title: z.string().min(1),
  situational_brief: z.string().min(1),
  rationale: z.string().min(1),
  recommended_action: z.enum(['keep_plan', 'downgrade_today', 'swap_rest', 'restructure_week']),
  decision_layer: z.string().min(1),
  risk_scores: ProposalRiskScoresSchema,
  affected_plan_ids: z.array(z.string()),
  diffs: z.array(ProposalDiffSchema),
  escalated_conversation_id: z.string().nullable(),
  decision_note: z.string().nullable(),
  decided_at: z.string().nullable(),
  expires_at: z.string().min(1),
  created_at: z.string().min(1),
  updated_at: z.string().min(1),
});
export type Proposal = z.infer<typeof ProposalSchema>;

/** Paginated list of proposals (`GET /api/v1/proposals`). */
export const ProposalsListResponseSchema = z.object({
  items: z.array(ProposalSchema),
  next_cursor: z.string().nullable(),
  has_more: z.boolean(),
  total_count: z.number().int().nullable(),
});
export type ProposalsListResponse = z.infer<typeof ProposalsListResponseSchema>;

/** Proposal accept response (`POST /api/v1/proposals/{id}/accept`). */
export const AcceptProposalResponseSchema = z.object({
  proposal: ProposalSchema,
  updated_plan_ids: z.array(z.string()),
  updated_session_ids: z.array(z.string()),
});
export type AcceptProposalResponse = z.infer<typeof AcceptProposalResponseSchema>;

/** Proposal escalation response (`POST /api/v1/proposals/{id}/escalate`). */
export const EscalateProposalResponseSchema = z.object({
  proposal: ProposalSchema,
  conversation_id: z.string().min(1),
});
export type EscalateProposalResponse = z.infer<typeof EscalateProposalResponseSchema>;

/** Activity summary item (`GET /api/v1/telemetry/activities`). */
export const ActivitySummarySchema = z.object({
  activity_id: z.string().min(1),
  source: z.string().min(1),
  sport: DashboardSportSchema,
  sub_sport: z.string().nullable(),
  name: z.string().min(1),
  start_time: z.string().min(1),
  local_date: z.string().min(1),
  duration_sec: z.number(),
  moving_time_sec: z.number().nullable(),
  distance_m: z.number().nullable(),
  elevation_gain_m: z.number().nullable(),
  avg_hr_bpm: z.number().nullable(),
  max_hr_bpm: z.number().nullable(),
  avg_power_watts: z.number().nullable(),
  normalized_power_watts: z.number().nullable(),
  avg_pace_sec_per_km: z.number().nullable(),
  avg_cadence: z.number().nullable(),
  calories: z.number().nullable(),
  training_load: z.number().nullable(),
  training_load_method: z.string().nullable(),
  strength_volume_kg: z.number().nullable(),
  matched_plan_id: z.string().nullable(),
  matched_session_id: z.string().nullable(),
  has_streams: z.boolean(),
});
export type ActivitySummary = z.infer<typeof ActivitySummarySchema>;

/** Paginated list of activities (`GET /api/v1/telemetry/activities`). */
export const ActivitiesListResponseSchema = z.object({
  items: z.array(ActivitySummarySchema),
  next_cursor: z.string().nullable(),
  has_more: z.boolean(),
  total_count: z.number().int().nullable(),
});
export type ActivitiesListResponse = z.infer<typeof ActivitiesListResponseSchema>;
