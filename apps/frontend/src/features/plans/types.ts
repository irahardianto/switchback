import { z } from 'zod';

/** Supported sport identifiers matching `api_contracts.md`. */
export const PlanSportIdSchema = z.enum([
  'running',
  'cycling',
  'swimming',
  'triathlon',
  'strength',
  'other',
]);
export type PlanSportId = z.infer<typeof PlanSportIdSchema>;

/** Training plan duration archetype (`date_bound` or `ongoing`). */
export const PlanKindSchema = z.enum(['date_bound', 'ongoing']);
export type PlanKind = z.infer<typeof PlanKindSchema>;

/** Training plan conflict resolution priority (`primary` or `supporting`). */
export const PlanPrioritySchema = z.enum(['primary', 'supporting']);
export type PlanPriority = z.infer<typeof PlanPrioritySchema>;

/** Lifecycle status of a training plan. */
export const PlanStatusSchema = z.enum(['active', 'paused', 'completed', 'archived']);
export type PlanStatus = z.infer<typeof PlanStatusSchema>;

/** Intensity classification for a planned workout session. */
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

/** Execution status of a planned workout session. */
export const SessionStatusSchema = z.enum([
  'scheduled',
  'completed',
  'skipped',
  'modified',
  'rest',
]);
export type SessionStatus = z.infer<typeof SessionStatusSchema>;

const IsoDateSchema = z.string().regex(/^\d{4}-\d{2}-\d{2}$/, 'Expected YYYY-MM-DD calendar date');

/** Quantifiable target metric attached to a training plan. */
export const GoalMetricSchema = z.object({
  metric_type: z.string().min(1),
  distance_label: z.string().nullable().optional(),
  target_value: z.number(),
  unit: z.string().min(1),
});
export type GoalMetric = z.infer<typeof GoalMetricSchema>;

/** Single scheduled workout belonging to a plan. */
export const PlannedSessionSchema = z.object({
  session_id: z.string().min(1),
  plan_id: z.string().min(1),
  date: IsoDateSchema,
  sport: PlanSportIdSchema,
  title: z.string().min(1),
  intensity: SessionIntensitySchema,
  planned_duration_min: z.number().int().nonnegative(),
  planned_load: z.number().nonnegative(),
  status: SessionStatusSchema,
  description: z.string().nullable().optional(),
  matched_activity_id: z.string().nullable().optional(),
});
export type PlannedSession = z.infer<typeof PlannedSessionSchema>;

/** Plan summary returned in `GET /api/v1/plans`. */
export const PlanSummarySchema = z.object({
  plan_id: z.string().min(1),
  title: z.string().min(1),
  kind: PlanKindSchema,
  priority: PlanPrioritySchema,
  status: PlanStatusSchema,
  sports: z.array(PlanSportIdSchema).min(1),
  start_date: IsoDateSchema,
  target_date: IsoDateSchema.nullable(),
  goal_metric: GoalMetricSchema.nullable(),
  weekly_target_hours: z.number().nonnegative(),
  weekly_target_load: z.number().nonnegative(),
  progress_pct: z.number().min(0).max(100),
  adherence_pct: z.number().min(0).max(100),
  current_phase: z.string().nullable().optional(),
  notes: z.string().nullable(),
  created_at: z.string().min(1).optional(),
  updated_at: z.string().min(1).optional(),
});
export type PlanSummary = z.infer<typeof PlanSummarySchema>;

/** Full plan detail response (`GET /api/v1/plans/{plan_id}`, `POST /api/v1/plans`). */
export const PlanDetailResponseSchema = PlanSummarySchema.extend({
  sessions: z.array(PlannedSessionSchema),
  created_at: z.string().min(1),
  updated_at: z.string().min(1),
});
export type PlanDetailResponse = z.infer<typeof PlanDetailResponseSchema>;

/** Envelope returned by `GET /api/v1/plans`. */
export const PlansListResponseSchema = z.object({
  items: z.array(PlanSummarySchema),
});
export type PlansListResponse = z.infer<typeof PlansListResponseSchema>;

/** Query parameters for `GET /api/v1/plans`. */
export interface ListPlansFilters {
  readonly status?: PlanStatus | undefined;
  readonly kind?: PlanKind | undefined;
}

/** Request payload for creating a training plan (`POST /api/v1/plans`). */
export const CreatePlanRequestSchema = z
  .object({
    title: z.string().trim().min(1, 'Plan title is required.').max(120, 'Max 120 characters.'),
    kind: PlanKindSchema,
    priority: PlanPrioritySchema,
    sports: z.array(PlanSportIdSchema).min(1, 'Select at least one sport.'),
    start_date: IsoDateSchema,
    target_date: IsoDateSchema.nullable(),
    goal_metric: GoalMetricSchema.nullable().optional(),
    weekly_target_hours: z
      .number()
      .positive('Weekly target hours must be positive.')
      .max(40, 'Weekly target hours cannot exceed 40.'),
    weekly_target_load: z
      .number()
      .positive('Weekly target load must be positive.')
      .max(3000, 'Weekly target load cannot exceed 3000 TSS.'),
    notes: z.string().max(1000).nullable().optional(),
    generate_with_ai: z.boolean().optional(),
  })
  .superRefine((val, ctx) => {
    if (val.kind === 'date_bound') {
      if (!val.target_date) {
        ctx.addIssue({
          code: 'custom',
          path: ['target_date'],
          message: 'Target date is required for date-bound plans.',
        });
        return;
      }
      if (val.target_date < val.start_date) {
        ctx.addIssue({
          code: 'custom',
          path: ['target_date'],
          message: 'Target date must be on or after the start date.',
        });
      }
    } else if (val.target_date !== null) {
      ctx.addIssue({
        code: 'custom',
        path: ['target_date'],
        message: 'Ongoing plans cannot have a fixed target date.',
      });
    }
  });
export type CreatePlanRequest = z.infer<typeof CreatePlanRequestSchema>;

/** Partial update payload for `PATCH /api/v1/plans/{plan_id}`. */
export const UpdatePlanRequestSchema = z.object({
  title: z.string().trim().min(1, 'Plan title is required.').max(120).optional(),
  priority: PlanPrioritySchema.optional(),
  status: PlanStatusSchema.optional(),
  target_date: IsoDateSchema.nullable().optional(),
  goal_metric: GoalMetricSchema.nullable().optional(),
  weekly_target_hours: z.number().positive().max(40).optional(),
  weekly_target_load: z.number().positive().max(3000).optional(),
  notes: z.string().max(1000).nullable().optional(),
});
export type UpdatePlanRequest = z.infer<typeof UpdatePlanRequestSchema>;

/** Priority update payload for `PUT /api/v1/plans/{plan_id}/priority`. */
export const UpdatePlanPriorityRequestSchema = z.object({
  priority: PlanPrioritySchema,
});
export type UpdatePlanPriorityRequest = z.infer<typeof UpdatePlanPriorityRequestSchema>;

/** Partial session update payload for `PATCH /api/v1/plans/{plan_id}/sessions/{session_id}`. */
export const UpdateSessionRequestSchema = z.object({
  date: IsoDateSchema.optional(),
  title: z.string().trim().min(1).max(140).optional(),
  intensity: SessionIntensitySchema.optional(),
  planned_duration_min: z.number().int().nonnegative().max(600).optional(),
  planned_load: z.number().nonnegative().max(1000).optional(),
  status: SessionStatusSchema.optional(),
  description: z.string().max(1000).nullable().optional(),
});
export type UpdateSessionRequest = z.infer<typeof UpdateSessionRequestSchema>;

/** Session item inside the unified multi-plan daily schedule. */
export const ScheduleSessionSchema = z.object({
  session_id: z.string().min(1),
  plan_id: z.string().min(1),
  plan_title: z.string().min(1),
  plan_priority: PlanPrioritySchema,
  sport: PlanSportIdSchema,
  title: z.string().min(1),
  intensity: SessionIntensitySchema,
  planned_duration_min: z.number().int().nonnegative(),
  planned_load: z.number().nonnegative(),
  status: SessionStatusSchema,
  description: z.string().nullable().optional(),
  matched_activity_id: z.string().nullable().optional(),
});
export type ScheduleSession = z.infer<typeof ScheduleSessionSchema>;

/** Completed activity summary attached to a unified schedule day. */
export const ScheduleCompletedActivitySchema = z.object({
  activity_id: z.string().min(1),
  name: z.string().min(1),
  sport: PlanSportIdSchema,
  duration_min: z.number().nonnegative(),
  training_load: z.number().nullable().optional(),
});
export type ScheduleCompletedActivity = z.infer<typeof ScheduleCompletedActivitySchema>;

/** Single day inside `GET /api/v1/plans/schedule`. */
export const ScheduleDaySchema = z.object({
  date: IsoDateSchema,
  readiness_score: z.number().int().min(0).max(100).nullable(),
  daily_budget_load: z.number().nonnegative(),
  planned_load: z.number().nonnegative(),
  completed_load: z.number().nonnegative(),
  has_conflict: z.boolean(),
  conflict_reason: z.string().nullable(),
  sessions: z.array(ScheduleSessionSchema),
  completed_activities: z.array(ScheduleCompletedActivitySchema),
});
export type ScheduleDay = z.infer<typeof ScheduleDaySchema>;

/** Unified weekly multi-plan schedule (`GET /api/v1/plans/schedule`). */
export const UnifiedScheduleResponseSchema = z.object({
  start_date: IsoDateSchema,
  end_date: IsoDateSchema,
  weekly_budget_load: z.number().nonnegative(),
  weekly_planned_load: z.number().nonnegative(),
  weekly_completed_load: z.number().nonnegative(),
  days: z.array(ScheduleDaySchema),
});
export type UnifiedScheduleResponse = z.infer<typeof UnifiedScheduleResponseSchema>;

/** Query parameters for `GET /api/v1/plans/schedule`. */
export interface ScheduleQueryParams {
  readonly start_date?: string | undefined;
  readonly end_date?: string | undefined;
}

/** Single benchmark projection entry on a plan (`GET /api/v1/plans/{plan_id}/benchmarks`). */
export const PlanBenchmarkItemSchema = z.object({
  label: z.string().min(1),
  value: z.number(),
  unit: z.string().min(1),
  trend_30d: z.number().nullable(),
});
export type PlanBenchmarkItem = z.infer<typeof PlanBenchmarkItemSchema>;

/** Plan-specific benchmark projection response (`GET /api/v1/plans/{plan_id}/benchmarks`). */
export const PlanBenchmarksResponseSchema = z.object({
  plan_id: z.string().min(1),
  kind: PlanKindSchema,
  computed_at: z.string().min(1),
  goal_metric: GoalMetricSchema.nullable(),
  current_projection: z.number().nullable(),
  delta_to_goal: z.number().nullable(),
  on_track: z.boolean(),
  benchmarks: z.array(PlanBenchmarkItemSchema),
});
export type PlanBenchmarksResponse = z.infer<typeof PlanBenchmarksResponseSchema>;

/** Running VDOT/Riegel race time prediction (`GET /api/v1/telemetry/benchmarks`). */
export const RunningPredictionSchema = z.object({
  distance_label: z.string().min(1),
  distance_m: z.number().positive(),
  projected_time_sec: z.number().positive(),
  pace_sec_per_km: z.number().positive(),
});
export type RunningPrediction = z.infer<typeof RunningPredictionSchema>;

/** Cycling power curve point (`GET /api/v1/telemetry/benchmarks`). */
export const PowerCurvePointSchema = z.object({
  duration_sec: z.number().int().positive(),
  label: z.string().min(1),
  watts: z.number().nonnegative(),
  w_per_kg: z.number().nonnegative().nullable(),
});
export type PowerCurvePoint = z.infer<typeof PowerCurvePointSchema>;

/** Deterministic multi-sport engine benchmarks (`GET /api/v1/telemetry/benchmarks`). */
export const TelemetryBenchmarksResponseSchema = z.object({
  computed_at: z.string().min(1),
  running: z
    .object({
      vdot: z.number().positive().nullable(),
      source_method: z.string().min(1),
      predictions: z.array(RunningPredictionSchema),
    })
    .nullable(),
  cycling: z.object({
    estimated_ftp_watts: z.number().nonnegative().nullable(),
    w_per_kg: z.number().nonnegative().nullable(),
    power_curve: z.array(PowerCurvePointSchema),
  }),
  swimming: z.object({
    critical_swim_speed_sec_per_100m: z.number().positive().nullable(),
    projected_400m_sec: z.number().positive().nullable(),
    projected_1500m_sec: z.number().positive().nullable(),
    projected_1900m_sec: z.number().positive().nullable(),
  }),
  general_health: z.object({
    vo2_max_latest: z.number().positive().nullable(),
    vo2_max_delta_30d: z.number().nullable(),
    zone2_weekly_minutes: z.number().nonnegative().nullable(),
    hrv_stability_index: z.number().min(0).max(1).nullable(),
  }),
});
export type TelemetryBenchmarksResponse = z.infer<typeof TelemetryBenchmarksResponseSchema>;
