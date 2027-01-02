import { z } from 'zod';

/** Canonical sport categories matching `GET /api/v1/telemetry/comparisons`. */
export const ComparisonSportSchema = z.enum([
  'running',
  'cycling',
  'swimming',
  'triathlon',
  'strength',
  'other',
]);
export type ComparisonSport = z.infer<typeof ComparisonSportSchema>;

/** Unfiltered history coverage summary embedded in comparisons responses. */
export const HistoryCoverageSchema = z.object({
  earliest_activity_date: z.string().nullable(),
  earliest_wellness_date: z.string().nullable(),
  total_activities: z.number().int().nonnegative(),
  total_wellness_days: z.number().int().nonnegative(),
  years_covered: z.array(z.number().int()),
});
export type HistoryCoverage = z.infer<typeof HistoryCoverageSchema>;

/** Per-sport volume rollup within a comparison period snapshot. */
export const SportVolumeSummarySchema = z.object({
  sport: ComparisonSportSchema,
  sessions: z.number().int().nonnegative(),
  duration_sec: z.number().nonnegative(),
  distance_m: z.number().nonnegative(),
  elevation_gain_m: z.number(),
  total_tss: z.number().nonnegative(),
});
export type SportVolumeSummary = z.infer<typeof SportVolumeSummarySchema>;

/** Training load metrics aggregated across a comparison period. */
export const PeriodLoadMetricsSchema = z.object({
  total_tss: z.number().nonnegative(),
  avg_ctl: z.number().nullable(),
  end_ctl: z.number().nullable(),
  active_days: z.number().int().nonnegative(),
});
export type PeriodLoadMetrics = z.infer<typeof PeriodLoadMetricsSchema>;

/** Wellness averages aggregated across a comparison period. */
export const PeriodWellnessAveragesSchema = z.object({
  avg_hrv_ms: z.number().nullable(),
  avg_rhr_bpm: z.number().nullable(),
  avg_sleep_sec: z.number().nullable(),
  avg_sleep_score: z.number().nullable(),
  avg_vo2_max_running: z.number().nullable(),
  avg_vo2_max_cycling: z.number().nullable(),
  wellness_days: z.number().int().nonnegative(),
});
export type PeriodWellnessAverages = z.infer<typeof PeriodWellnessAveragesSchema>;

/** Summary-level performance benchmarks observed during a comparison period. */
export const PeriodBenchmarksSchema = z.object({
  best_vdot: z.number().nullable(),
  best_ftp_watts: z.number().nullable(),
  best_css_sec_per_100m: z.number().nullable(),
});
export type PeriodBenchmarks = z.infer<typeof PeriodBenchmarksSchema>;

/** Deterministic period rollup snapshot returned by `GET /api/v1/telemetry/comparisons`. */
export const PeriodSnapshotSchema = z.object({
  label: z.string().min(1),
  start_date: z.string().min(1),
  end_date: z.string().min(1),
  has_data: z.boolean(),
  total_sessions: z.number().int().nonnegative(),
  total_duration_sec: z.number().nonnegative(),
  total_distance_m: z.number().nonnegative(),
  total_elevation_gain_m: z.number(),
  load: PeriodLoadMetricsSchema,
  by_sport: z.array(SportVolumeSummarySchema),
  wellness: PeriodWellnessAveragesSchema,
  benchmarks: PeriodBenchmarksSchema,
});
export type PeriodSnapshot = z.infer<typeof PeriodSnapshotSchema>;

/** Safe nullable comparison delta between a current value and its baseline. */
export const MetricDeltaSchema = z.object({
  current: z.number().nullable(),
  baseline: z.number().nullable(),
  abs: z.number().nullable(),
  pct: z.number().nullable(),
});
export type MetricDelta = z.infer<typeof MetricDeltaSchema>;

/** Full set of deltas comparing two equal-window period snapshots. */
export const PeriodDeltasSchema = z.object({
  sessions: MetricDeltaSchema,
  duration_sec: MetricDeltaSchema,
  distance_m: MetricDeltaSchema,
  elevation_gain_m: MetricDeltaSchema,
  total_tss: MetricDeltaSchema,
  avg_ctl: MetricDeltaSchema,
  end_ctl: MetricDeltaSchema,
  active_days: MetricDeltaSchema,
  avg_hrv_ms: MetricDeltaSchema,
  avg_rhr_bpm: MetricDeltaSchema,
  avg_sleep_sec: MetricDeltaSchema,
  avg_sleep_score: MetricDeltaSchema,
  avg_vo2_max_running: MetricDeltaSchema,
  avg_vo2_max_cycling: MetricDeltaSchema,
  best_vdot: MetricDeltaSchema,
  best_ftp_watts: MetricDeltaSchema,
  best_css_sec_per_100m: MetricDeltaSchema,
});
export type PeriodDeltas = z.infer<typeof PeriodDeltasSchema>;

/** Month-over-Month and matched prior-year-month comparison block. */
export const MomComparisonSchema = z.object({
  current: PeriodSnapshotSchema,
  previous_month: PeriodSnapshotSchema,
  prior_year_month: PeriodSnapshotSchema,
  vs_previous_month: PeriodDeltasSchema,
  vs_prior_year_month: PeriodDeltasSchema,
});
export type MomComparison = z.infer<typeof MomComparisonSchema>;

/** Matched-elapsed-day Year-to-Date series and prior-year deltas. */
export const YtdComparisonSchema = z.object({
  series: z.array(PeriodSnapshotSchema),
  vs_prior_year: PeriodDeltasSchema.nullable(),
});
export type YtdComparison = z.infer<typeof YtdComparisonSchema>;

/** Authoritative wire response for `GET /api/v1/telemetry/comparisons`. */
export const TrainingComparisonsResponseSchema = z.object({
  as_of_date: z.string().min(1),
  years: z.number().int().min(1).max(5),
  sport: ComparisonSportSchema.nullable(),
  coverage: HistoryCoverageSchema,
  mom: MomComparisonSchema,
  ytd: YtdComparisonSchema,
  calendar_years: z.array(PeriodSnapshotSchema),
});
export type TrainingComparisonsResponse = z.infer<typeof TrainingComparisonsResponseSchema>;

/** Optional query parameters accepted by `GET /api/v1/telemetry/comparisons`. */
export interface ComparisonsQueryParams {
  readonly as_of_date?: string | undefined;
  readonly years?: number | undefined;
  readonly sport?: ComparisonSport | undefined;
}

/** Supported multi-year selector options on the MoM & YoY sub-view. */
export type YearSpanOption = 2 | 3 | 5;

/** Top-level chart mode tabs in `YtdComparisonChart.vue`. */
export type ComparisonChartMode = 'by_sport' | 'annual_volume' | 'benchmarks';

/** Secondary volume metric toggle for `By Sport (YTD)` and `Annual Volume` modes. */
export type VolumeMetric = 'hours' | 'distance' | 'tss';

/** Secondary benchmark metric toggle for `Benchmarks` mode. */
export type BenchmarkMetric = 'vdot' | 'ftp' | 'css';

/** Sortable columns for `AnnualComparisonTable.vue`. */
export type AnnualSortColumn =
  'year' | 'sessions' | 'hours' | 'distance' | 'elevation' | 'tss' | 'avg_ctl' | 'avg_hrv';
