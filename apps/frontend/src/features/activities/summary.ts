import type { ActivityDetailResponse, ActivitySummary } from './types';

/** Projects a full `ActivityDetailResponse` down to its list-row `ActivitySummary` shape. */
export function toActivitySummary(detail: ActivityDetailResponse): ActivitySummary {
  return {
    activity_id: detail.activity_id,
    source: detail.source,
    sport: detail.sport,
    sub_sport: detail.sub_sport,
    name: detail.name,
    start_time: detail.start_time,
    local_date: detail.local_date,
    duration_sec: detail.duration_sec,
    moving_time_sec: detail.moving_time_sec,
    distance_m: detail.distance_m,
    elevation_gain_m: detail.elevation_gain_m,
    avg_hr_bpm: detail.avg_hr_bpm,
    max_hr_bpm: detail.max_hr_bpm,
    avg_power_watts: detail.avg_power_watts,
    normalized_power_watts: detail.normalized_power_watts,
    avg_pace_sec_per_km: detail.avg_pace_sec_per_km,
    avg_cadence: detail.avg_cadence,
    calories: detail.calories,
    training_load: detail.training_load,
    training_load_method: detail.training_load_method,
    strength_volume_kg: detail.strength_volume_kg,
    matched_plan_id: detail.matched_plan_id,
    matched_session_id: detail.matched_session_id,
    has_streams: detail.has_streams,
    ...(detail.fit_parsed !== undefined ? { fit_parsed: detail.fit_parsed } : {}),
  };
}
