import { z } from 'zod';

/** Readiness classification returned by `GET /api/v1/readiness/overview` and `/trends`. */
export const ReadinessStatusSchema = z.enum([
  'balanced',
  'caution',
  'overreaching',
  'insufficient_data',
]);
export type ReadinessStatus = z.infer<typeof ReadinessStatusSchema>;

/** Acute:Chronic Workload Ratio (ACWR) risk zone classification. */
export const AcwrZoneSchema = z.enum(['undertraining', 'optimal', 'elevated', 'high_risk']);
export type AcwrZone = z.infer<typeof AcwrZoneSchema>;

/** Decision layer that produced triage guidance. */
export const DecisionLayerSchema = z.enum(['deterministic', 'jev', 'llm_fallback', 'mock']);
export type DecisionLayer = z.infer<typeof DecisionLayerSchema>;

/** Recommended daily training adjustment from readiness triage. */
export const RecommendedActionSchema = z.enum([
  'keep_plan',
  'downgrade_today',
  'swap_rest',
  'restructure_week',
]);
export type RecommendedAction = z.infer<typeof RecommendedActionSchema>;

/** Life event category matching `api_contracts.md`. */
export const LifeEventKindSchema = z.enum([
  'travel',
  'illness',
  'injury',
  'late_night',
  'high_work_stress',
  'poor_sleep',
  'altitude',
  'other',
]);
export type LifeEventKind = z.infer<typeof LifeEventKindSchema>;

/** Impact severity for a logged life event. */
export const LifeEventSeveritySchema = z.enum(['low', 'moderate', 'high']);
export type LifeEventSeverity = z.infer<typeof LifeEventSeveritySchema>;

/** Rolling CTL / ATL / TSB / ACWR training load summary. */
export const TrainingLoadSummarySchema = z.object({
  ctl: z.number(),
  atl: z.number(),
  tsb: z.number(),
  acwr: z.number().nullable(),
  acwr_zone: AcwrZoneSchema.nullable(),
});
export type TrainingLoadSummary = z.infer<typeof TrainingLoadSummarySchema>;

/** Physiological recovery signals compared against 7d and 30d baselines. */
export const ReadinessSignalsSchema = z.object({
  hrv_ms: z.number().nullable(),
  hrv_baseline_7d_ms: z.number().nullable(),
  hrv_baseline_30d_ms: z.number().nullable(),
  hrv_delta_pct: z.number().nullable(),
  resting_hr_bpm: z.number().nullable(),
  resting_hr_baseline_30d: z.number().nullable(),
  resting_hr_delta_bpm: z.number().nullable(),
  sleep_duration_min: z.number().nullable(),
  sleep_debt_hours_7d: z.number().nullable(),
  body_battery_morning: z.number().nullable(),
  stress_avg: z.number().nullable(),
});
export type ReadinessSignals = z.infer<typeof ReadinessSignalsSchema>;

/** Layer 2 triage risk assessment attached to readiness overview. */
export const ReadinessTriageSchema = z.object({
  decision_layer: DecisionLayerSchema,
  overtraining_risk: z.number(),
  missed_key_session: z.number(),
  schedule_conflict: z.number(),
  recommended_action: RecommendedActionSchema,
  confidence: z.number(),
  session_readiness_fit: z.number(),
});
export type ReadinessTriage = z.infer<typeof ReadinessTriageSchema>;

/** Compact active life-event summary embedded inside readiness overview. */
export const ActiveLifeEventSummarySchema = z.object({
  event_id: z.string().min(1),
  kind: LifeEventKindSchema,
  title: z.string().min(1),
  start_date: z.string().min(1),
  end_date: z.string().nullable(),
  severity: LifeEventSeveritySchema,
});
export type ActiveLifeEventSummary = z.infer<typeof ActiveLifeEventSummarySchema>;

/** Individual guardrail factor contributing to the daily readiness score. */
export const ReadinessFactorSchema = z.object({
  code: z.string().min(1),
  impact: z.number(),
  summary: z.string().min(1),
});
export type ReadinessFactor = z.infer<typeof ReadinessFactorSchema>;

/** Daily readiness overview response (`GET /api/v1/readiness/overview`). */
export const ReadinessOverviewSchema = z.object({
  date: z.string().min(1),
  score: z.number(),
  status: ReadinessStatusSchema,
  training_load: TrainingLoadSummarySchema,
  signals: ReadinessSignalsSchema,
  triage: ReadinessTriageSchema,
  active_life_events: z.array(ActiveLifeEventSummarySchema),
  factors: z.array(ReadinessFactorSchema),
  pending_proposal_count: z.number().int(),
  computed_at: z.string().min(1),
});
export type ReadinessOverview = z.infer<typeof ReadinessOverviewSchema>;

/** Single daily point in `GET /api/v1/readiness/trends`. */
export const ReadinessTrendPointSchema = z.object({
  date: z.string().min(1),
  readiness_score: z.number(),
  status: ReadinessStatusSchema,
  ctl: z.number(),
  atl: z.number(),
  tsb: z.number(),
  acwr: z.number().nullable(),
  daily_load: z.number(),
  hrv_ms: z.number().nullable(),
  hrv_baseline_7d_ms: z.number().nullable(),
  hrv_baseline_30d_ms: z.number().nullable(),
  resting_hr_bpm: z.number().nullable(),
  sleep_duration_min: z.number().nullable(),
  stress_avg: z.number().nullable(),
});
export type ReadinessTrendPoint = z.infer<typeof ReadinessTrendPointSchema>;

/** Multi-day readiness and load trend series (`GET /api/v1/readiness/trends`). */
export const ReadinessTrendsResponseSchema = z.object({
  days: z.number().int(),
  start_date: z.string().min(1),
  end_date: z.string().min(1),
  points: z.array(ReadinessTrendPointSchema),
});
export type ReadinessTrendsResponse = z.infer<typeof ReadinessTrendsResponseSchema>;

/** Single daily wellness entry (`GET /api/v1/telemetry/wellness`). */
export const DailyWellnessItemSchema = z.object({
  date: z.string().min(1),
  sleep_duration_min: z.number().nullable(),
  sleep_score: z.number().nullable(),
  deep_sleep_min: z.number().nullable(),
  rem_sleep_min: z.number().nullable(),
  light_sleep_min: z.number().nullable(),
  awake_min: z.number().nullable(),
  hrv_overnight_ms: z.number().nullable(),
  hrv_status: z.string().nullable(),
  resting_hr_bpm: z.number().nullable(),
  body_battery_charged: z.number().nullable(),
  body_battery_drained: z.number().nullable(),
  body_battery_morning: z.number().nullable(),
  stress_avg: z.number().nullable(),
  spo2_avg_pct: z.number().nullable(),
  steps: z.number().nullable(),
  hydration_ml: z.number().nullable(),
  weight_kg: z.number().nullable(),
  vo2_max_running: z.number().nullable(),
  vo2_max_cycling: z.number().nullable(),
  fitness_age: z.number().nullable(),
});
export type DailyWellnessItem = z.infer<typeof DailyWellnessItemSchema>;

/** Multi-day wellness averages block. */
export const WellnessAveragesSchema = z.object({
  sleep_duration_min: z.number().nullable(),
  hrv_overnight_ms: z.number().nullable(),
  resting_hr_bpm: z.number().nullable(),
  stress_avg: z.number().nullable(),
});
export type WellnessAverages = z.infer<typeof WellnessAveragesSchema>;

/** Daily wellness history response (`GET /api/v1/telemetry/wellness`). */
export const WellnessResponseSchema = z.object({
  start_date: z.string().min(1),
  end_date: z.string().min(1),
  items: z.array(DailyWellnessItemSchema),
  averages: WellnessAveragesSchema,
});
export type WellnessResponse = z.infer<typeof WellnessResponseSchema>;

/** Full life-event entity (`GET /api/v1/readiness/life-events`). */
export const LifeEventSchema = z.object({
  event_id: z.string().min(1),
  kind: LifeEventKindSchema,
  title: z.string().min(1),
  start_date: z.string().min(1),
  end_date: z.string().nullable(),
  severity: LifeEventSeveritySchema,
  notes: z.string().nullable(),
  created_at: z.string().min(1),
  updated_at: z.string().min(1),
});
export type LifeEvent = z.infer<typeof LifeEventSchema>;

/** List wrapper for life events (`GET /api/v1/readiness/life-events`). */
export const LifeEventListResponseSchema = z.object({
  items: z.array(LifeEventSchema),
});
export type LifeEventListResponse = z.infer<typeof LifeEventListResponseSchema>;

const IsoDateSchema = z.string().regex(/^\d{4}-\d{2}-\d{2}$/, 'Use YYYY-MM-DD format.');

/** Create life-event payload (`POST /api/v1/readiness/life-events`). */
export const CreateLifeEventRequestSchema = z
  .object({
    kind: LifeEventKindSchema,
    title: z.string().trim().min(1, 'Title is required.').max(120, 'Title is too long.'),
    start_date: IsoDateSchema,
    end_date: IsoDateSchema.nullable().optional(),
    severity: LifeEventSeveritySchema,
    notes: z
      .string()
      .trim()
      .max(500, 'Notes must be 500 characters or fewer.')
      .nullable()
      .optional(),
    evaluate_proposals: z.boolean().optional(),
  })
  .refine((data) => !data.end_date || data.end_date >= data.start_date, {
    error: 'End date cannot precede start date.',
    path: ['end_date'],
  });
export type CreateLifeEventRequest = z.infer<typeof CreateLifeEventRequestSchema>;

/** Create life-event response (`POST /api/v1/readiness/life-events`). */
export const CreateLifeEventResponseSchema = z.object({
  event: LifeEventSchema,
  readiness_score: z.number(),
  proposal_id: z.string().nullable(),
});
export type CreateLifeEventResponse = z.infer<typeof CreateLifeEventResponseSchema>;

/** Partial life-event update payload (`PATCH /api/v1/readiness/life-events/{event_id}`). */
export const UpdateLifeEventRequestSchema = z
  .object({
    kind: LifeEventKindSchema.optional(),
    title: z.string().trim().min(1, 'Title is required.').max(120).optional(),
    start_date: IsoDateSchema.optional(),
    end_date: IsoDateSchema.nullable().optional(),
    severity: LifeEventSeveritySchema.optional(),
    notes: z.string().trim().max(500).nullable().optional(),
  })
  .refine((data) => !data.start_date || !data.end_date || data.end_date >= data.start_date, {
    error: 'End date cannot precede start date.',
    path: ['end_date'],
  });
export type UpdateLifeEventRequest = z.infer<typeof UpdateLifeEventRequestSchema>;

/** Supported time window choices on ReadinessView. */
export type ReadinessWindowDays = 7 | 30 | 90;

/** Semantic badge tone matching `BaseBadge`. */
export type UiBadgeTone =
  'neutral' | 'brand' | 'ready' | 'caution' | 'rest' | 'info' | 'primary-plan' | 'supporting-plan';

/** Semantic delta tone matching `MetricValue`. */
export type UiDeltaTone = 'neutral' | 'ready' | 'caution' | 'rest';

/** Semantic delta direction matching `MetricValue`. */
export type UiDeltaDirection = 'up' | 'down' | 'flat';

/** Optional query parameters for listing life events. */
export interface ListLifeEventsParams {
  readonly start_date?: string | undefined;
  readonly end_date?: string | undefined;
  readonly active_only?: boolean | undefined;
}

/** Optional query parameters for loading wellness telemetry. */
export interface WellnessQueryParams {
  readonly start_date?: string | undefined;
  readonly end_date?: string | undefined;
}
