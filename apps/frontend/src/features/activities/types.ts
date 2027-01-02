import { z } from 'zod';

/** Supported sport identifiers matching `.agentwork/api_contracts.md`. */
export const ActivitySportSchema = z.enum([
  'running',
  'cycling',
  'swimming',
  'triathlon',
  'strength',
  'other',
]);
export type ActivitySport = z.infer<typeof ActivitySportSchema>;

/** Summary activity item returned by `GET /api/v1/telemetry/activities`. */
export const ActivitySummarySchema = z.object({
  activity_id: z.string().min(1),
  source: z.string().min(1),
  sport: ActivitySportSchema,
  sub_sport: z.string().nullable(),
  name: z.string().min(1),
  start_time: z.string().min(1),
  local_date: z.string().min(1),
  duration_sec: z.number().nonnegative(),
  moving_time_sec: z.number().nonnegative().nullable(),
  distance_m: z.number().nonnegative().nullable(),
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
  fit_parsed: z.boolean().optional(),
});
export type ActivitySummary = z.infer<typeof ActivitySummarySchema>;

/** Lazy on-demand FIT parsing lifecycle state for the active activity detail view. */
export type FitFetchState = 'idle' | 'fetching' | 'error' | 'unavailable' | 'rate_limited';

/**
 * Normalizes whether an activity's FIT archive has been parsed, falling back cleanly
 * to `raw_fit_available` and `has_streams` for legacy mock payloads.
 */
export function isActivityFitParsed(
  activity: Pick<ActivitySummary, 'fit_parsed' | 'has_streams'> & {
    readonly raw_fit_available?: boolean;
  },
): boolean {
  if (activity.fit_parsed !== undefined) {
    return activity.fit_parsed;
  }
  return activity.raw_fit_available ?? activity.has_streams;
}

/** Cursor-paginated activity feed response (`GET /api/v1/telemetry/activities`). */
export const PaginatedActivitiesResponseSchema = z.object({
  items: z.array(ActivitySummarySchema),
  next_cursor: z.string().nullable(),
  has_more: z.boolean(),
  total_count: z.number().int().nullable(),
});
export type PaginatedActivitiesResponse = z.infer<typeof PaginatedActivitiesResponseSchema>;

/** Single lap or interval split within an activity detail response. */
export const ActivityLapSchema = z.object({
  lap_number: z.number().int().positive(),
  start_offset_sec: z.number().nonnegative(),
  duration_sec: z.number().nonnegative(),
  distance_m: z.number().nonnegative().nullable(),
  avg_hr_bpm: z.number().nullable(),
  avg_power_watts: z.number().nullable(),
  avg_pace_sec_per_km: z.number().nullable(),
  avg_cadence: z.number().nullable(),
});
export type ActivityLap = z.infer<typeof ActivityLapSchema>;

/** Detailed activity payload (`GET /api/v1/telemetry/activities/{activity_id}` & `upload-fit`). */
export const ActivityDetailResponseSchema = ActivitySummarySchema.extend({
  description: z.string().nullable(),
  laps: z.array(ActivityLapSchema),
  hr_zone_seconds: z.array(z.number().nonnegative()).nullable(),
  power_zone_seconds: z.array(z.number().nonnegative()).nullable(),
  aerobic_te: z.number().nullable(),
  anaerobic_te: z.number().nullable(),
  raw_fit_available: z.boolean(),
  updated_at: z.string().min(1),
});
export type ActivityDetailResponse = z.infer<typeof ActivityDetailResponseSchema>;

/** Columnar telemetry stream payload (`GET /api/v1/telemetry/activities/{activity_id}/streams`). */
export const ActivityStreamsResponseSchema = z.object({
  activity_id: z.string().min(1),
  sample_count: z.number().int().nonnegative(),
  original_sample_count: z.number().int().nonnegative(),
  timestamps_sec: z.array(z.number()),
  heart_rate_bpm: z.array(z.number().nullable()),
  power_watts: z.array(z.number().nullable()),
  cadence: z.array(z.number().nullable()),
  speed_mps: z.array(z.number().nullable()),
  altitude_m: z.array(z.number().nullable()),
  lat: z.array(z.number().nullable()),
  lon: z.array(z.number().nullable()),
  temperature_c: z.array(z.number().nullable()),
});
export type ActivityStreamsResponse = z.infer<typeof ActivityStreamsResponseSchema>;

/** Date range presets available in the activity filter bar. */
export type ActivityDateRangePreset = 'all' | '7d' | '30d' | '90d';

/** Sortable columns in the activity feed table. */
export type ActivitySortField = 'start_time' | 'duration_sec' | 'distance_m' | 'training_load';

/** Sort direction for activity feed ordering. */
export type SortDirection = 'asc' | 'desc';

/** Query parameters accepted by `GET /api/v1/telemetry/activities`. */
export interface ListActivitiesParams {
  readonly start_date?: string | undefined;
  readonly end_date?: string | undefined;
  readonly sport?: ActivitySport | undefined;
  readonly q?: string | undefined;
  readonly limit?: number | undefined;
  readonly cursor?: string | undefined;
}

/** Query parameters accepted by `GET /api/v1/telemetry/activities/{activity_id}/streams`. */
export interface GetActivityStreamsParams {
  readonly downsample_max_points?: number | undefined;
}

/** Multipart payload for uploading a `.fit` or `.zip` activity file. */
export interface UploadFitParams {
  readonly file: File;
  readonly name?: string | undefined;
}

/** Maximum compressed upload size allowed by the FIT upload endpoint (10 MiB). */
export const MAX_FIT_UPLOAD_BYTES = 10_485_760;

/** Supported file extensions for client-side FIT upload validation. */
export const ALLOWED_FIT_EXTENSIONS = ['.fit', '.zip'] as const;

/**
 * Validates a selected FIT or zipped FIT file before sending it to the server.
 *
 * @param file - Browser `File` object selected or dropped by the user.
 * @returns Human-readable validation error string, or `null` when valid.
 */
export function validateFitFile(file: File): string | null {
  const normalizedName = file.name.trim().toLowerCase();
  const hasValidExt = ALLOWED_FIT_EXTENSIONS.some((ext) => normalizedName.endsWith(ext));
  if (!hasValidExt) {
    return 'Unsupported file type. Select a .fit file or a .zip archive containing a .fit file.';
  }
  if (file.size <= 0) {
    return 'The selected file is empty.';
  }
  if (file.size > MAX_FIT_UPLOAD_BYTES) {
    return 'File exceeds the 10 MiB upload limit.';
  }
  return null;
}

/**
 * Computes `start_date` and `end_date` (`YYYY-MM-DD`) for a relative date preset.
 *
 * @param preset - Selected range preset (`all`, `7d`, `30d`, `90d`).
 * @param now - Reference date (defaults to current clock time).
 * @returns Date bounds or empty object when `'all'` is selected.
 */
export function resolveDateRangeBounds(
  preset: ActivityDateRangePreset,
  now: Date = new Date(),
): { readonly start_date?: string; readonly end_date?: string } {
  if (preset === 'all') {
    return {};
  }
  const days = preset === '7d' ? 7 : preset === '30d' ? 30 : 90;
  const endDate = now.toISOString().slice(0, 10);
  const start = new Date(now.getTime() - days * 86_400_000);
  const startDate = start.toISOString().slice(0, 10);
  return { start_date: startDate, end_date: endDate };
}
