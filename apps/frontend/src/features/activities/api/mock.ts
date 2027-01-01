import { ApiProblemError } from '@/lib/apiClient';
import { validateFitFile } from '../types';
import type {
  ActivityDetailResponse,
  ActivityLap,
  ActivityStreamsResponse,
  ActivitySummary,
  GetActivityStreamsParams,
  ListActivitiesParams,
  PaginatedActivitiesResponse,
  UploadFitParams,
} from '../types';
import type { ActivitiesApi } from './index';

interface SeedActivityRecord {
  readonly detail: ActivityDetailResponse;
  readonly streams: ActivityStreamsResponse | null;
}

function buildStreamSeries(params: {
  activityId: string;
  durationSec: number;
  points: number;
  baseHr: number;
  hrAmplitude: number;
  basePower: number | null;
  powerAmplitude: number;
  baseCadence: number | null;
  baseSpeedMps: number | null;
  baseAltitudeM: number | null;
  elevationGainM: number;
  baseTempC: number | null;
}): ActivityStreamsResponse {
  const {
    activityId,
    durationSec,
    points,
    baseHr,
    hrAmplitude,
    basePower,
    powerAmplitude,
    baseCadence,
    baseSpeedMps,
    baseAltitudeM,
    elevationGainM,
    baseTempC,
  } = params;

  const timestamps_sec: number[] = [];
  const heart_rate_bpm: Array<number | null> = [];
  const power_watts: Array<number | null> = [];
  const cadence: Array<number | null> = [];
  const speed_mps: Array<number | null> = [];
  const altitude_m: Array<number | null> = [];
  const lat: Array<number | null> = [];
  const lon: Array<number | null> = [];
  const temperature_c: Array<number | null> = [];

  for (let i = 0; i < points; i += 1) {
    const progress = points <= 1 ? 0 : i / (points - 1);
    const wave = Math.sin(progress * Math.PI * 4);
    const surge = Math.sin(progress * Math.PI * 10);

    timestamps_sec.push(Math.round(progress * durationSec));
    heart_rate_bpm.push(Math.round(baseHr + progress * 14 + wave * hrAmplitude));
    power_watts.push(
      basePower !== null ? Math.max(80, Math.round(basePower + surge * powerAmplitude)) : null,
    );
    cadence.push(
      baseCadence !== null ? Math.round(baseCadence + Math.cos(progress * Math.PI * 6) * 4) : null,
    );
    speed_mps.push(
      baseSpeedMps !== null ? Number((baseSpeedMps + wave * 0.28 + surge * 0.12).toFixed(2)) : null,
    );
    altitude_m.push(
      baseAltitudeM !== null
        ? Number((baseAltitudeM + Math.sin(progress * Math.PI) * elevationGainM).toFixed(1))
        : null,
    );
    lat.push(baseAltitudeM !== null ? Number((39.981 + progress * 0.018).toFixed(5)) : null);
    lon.push(baseAltitudeM !== null ? Number((-105.271 + progress * 0.015).toFixed(5)) : null);
    temperature_c.push(baseTempC !== null ? Number((baseTempC - progress * 1.2).toFixed(1)) : null);
  }

  return {
    activity_id: activityId,
    sample_count: points,
    original_sample_count: durationSec,
    timestamps_sec,
    heart_rate_bpm,
    power_watts,
    cadence,
    speed_mps,
    altitude_m,
    lat,
    lon,
    temperature_c,
  };
}

function buildLaps(
  count: number,
  lapDuration: number,
  lapDistance: number | null,
  avgHr: number | null,
  avgPower: number | null,
  avgPace: number | null,
  avgCadence: number | null,
): ActivityLap[] {
  const laps: ActivityLap[] = [];
  for (let i = 0; i < count; i += 1) {
    const delta = i % 2 === 0 ? -3 : 4;
    laps.push({
      lap_number: i + 1,
      start_offset_sec: i * lapDuration,
      duration_sec: lapDuration,
      distance_m: lapDistance,
      avg_hr_bpm: avgHr !== null ? avgHr + delta : null,
      avg_power_watts: avgPower !== null ? avgPower + delta * 3 : null,
      avg_pace_sec_per_km: avgPace !== null ? Number((avgPace - delta * 1.1).toFixed(1)) : null,
      avg_cadence: avgCadence,
    });
  }
  return laps;
}

function createSeedRecords(): SeedActivityRecord[] {
  const records: SeedActivityRecord[] = [
    {
      detail: {
        activity_id: '17823400123',
        source: 'garmin_personal_api',
        sport: 'running',
        sub_sport: 'trail_running',
        name: 'Morning Table Mesa Threshold',
        start_time: '2026-12-29T13:30:00Z',
        local_date: '2026-12-29',
        duration_sec: 3120,
        moving_time_sec: 3085,
        distance_m: 10_420,
        elevation_gain_m: 142,
        avg_hr_bpm: 158,
        max_hr_bpm: 177,
        avg_power_watts: 312,
        normalized_power_watts: 321,
        avg_pace_sec_per_km: 299.4,
        avg_cadence: 176,
        calories: 684,
        training_load: 68.5,
        training_load_method: 'hr_trimp',
        strength_volume_kg: null,
        matched_plan_id: 'plan-hm-2027',
        matched_session_id: 'sess-042',
        has_streams: true,
        description: '3 x 8 min threshold cruise intervals along lower Mesa trail.',
        laps: buildLaps(5, 624, 2084, 158, 312, 299.4, 176),
        hr_zone_seconds: [180, 740, 820, 1180, 200],
        power_zone_seconds: [120, 620, 760, 1090, 380, 110, 40],
        aerobic_te: 3.6,
        anaerobic_te: 1.4,
        raw_fit_available: true,
        updated_at: '2026-12-29T15:00:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400123',
        durationSec: 3120,
        points: 60,
        baseHr: 142,
        hrAmplitude: 14,
        basePower: 305,
        powerAmplitude: 32,
        baseCadence: 176,
        baseSpeedMps: 3.34,
        baseAltitudeM: 1632,
        elevationGainM: 142,
        baseTempC: 6.5,
      }),
    },
    {
      detail: {
        activity_id: '17823400119',
        source: 'garmin_personal_api',
        sport: 'cycling',
        sub_sport: 'gravel_cycling',
        name: 'Lefthand Canyon Gravel Tempo',
        start_time: '2026-12-27T15:10:00Z',
        local_date: '2026-12-27',
        duration_sec: 5400,
        moving_time_sec: 5310,
        distance_m: 44_800,
        elevation_gain_m: 785,
        avg_hr_bpm: 147,
        max_hr_bpm: 171,
        avg_power_watts: 224,
        normalized_power_watts: 242,
        avg_pace_sec_per_km: null,
        avg_cadence: 88,
        calories: 1210,
        training_load: 94.0,
        training_load_method: 'power_tss',
        strength_volume_kg: null,
        matched_plan_id: 'plan-gravel-2027',
        matched_session_id: 'sess-039',
        has_streams: true,
        description: 'Steady Zone 2/3 climbing block up Olde Stage and Lefthand.',
        laps: buildLaps(4, 1350, 11_200, 147, 224, null, 88),
        hr_zone_seconds: [420, 2100, 1920, 840, 120],
        power_zone_seconds: [540, 1680, 1420, 1120, 410, 180, 50],
        aerobic_te: 3.9,
        anaerobic_te: 0.8,
        raw_fit_available: true,
        updated_at: '2026-12-27T17:15:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400119',
        durationSec: 5400,
        points: 60,
        baseHr: 134,
        hrAmplitude: 12,
        basePower: 224,
        powerAmplitude: 48,
        baseCadence: 88,
        baseSpeedMps: 8.3,
        baseAltitudeM: 1680,
        elevationGainM: 785,
        baseTempC: 4.2,
      }),
    },
    {
      detail: {
        activity_id: '17823400115',
        source: 'garmin_personal_api',
        sport: 'swimming',
        sub_sport: 'lap_swimming',
        name: 'CSS 200m Repeats (25m Pool)',
        start_time: '2026-12-26T13:00:00Z',
        local_date: '2026-12-26',
        duration_sec: 2700,
        moving_time_sec: 2340,
        distance_m: 2600,
        elevation_gain_m: 0,
        avg_hr_bpm: 139,
        max_hr_bpm: 162,
        avg_power_watts: null,
        normalized_power_watts: null,
        avg_pace_sec_per_km: 1060,
        avg_cadence: 31,
        calories: 510,
        training_load: 48.2,
        training_load_method: 'hr_trimp',
        strength_volume_kg: null,
        matched_plan_id: 'plan-tri-2027',
        matched_session_id: 'sess-037',
        has_streams: true,
        description: '400m warm-up, 8 x 200m at CSS +2s on 20s rest, 600m pull cool-down.',
        laps: buildLaps(4, 675, 650, 139, null, 1060, 31),
        hr_zone_seconds: [480, 1140, 780, 260, 40],
        power_zone_seconds: null,
        aerobic_te: 2.8,
        anaerobic_te: 0.5,
        raw_fit_available: true,
        updated_at: '2026-12-26T14:15:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400115',
        durationSec: 2700,
        points: 45,
        baseHr: 126,
        hrAmplitude: 11,
        basePower: null,
        powerAmplitude: 0,
        baseCadence: 31,
        baseSpeedMps: 0.96,
        baseAltitudeM: null,
        elevationGainM: 0,
        baseTempC: null,
      }),
    },
    {
      detail: {
        activity_id: '17823400110',
        source: 'garmin_personal_api',
        sport: 'strength',
        sub_sport: 'strength_training',
        name: 'Posterior Chain & Single-Leg Stability',
        start_time: '2026-12-25T17:30:00Z',
        local_date: '2026-12-25',
        duration_sec: 2880,
        moving_time_sec: 2400,
        distance_m: null,
        elevation_gain_m: null,
        avg_hr_bpm: 114,
        max_hr_bpm: 141,
        avg_power_watts: null,
        normalized_power_watts: null,
        avg_pace_sec_per_km: null,
        avg_cadence: null,
        calories: 320,
        training_load: 34.0,
        training_load_method: 'session_rpe',
        strength_volume_kg: 4860,
        matched_plan_id: 'plan-durability',
        matched_session_id: 'sess-035',
        has_streams: false,
        description:
          'Trap-bar deadlifts, Bulgarian split squats, heavy calf raises, core anti-rotation.',
        laps: [],
        hr_zone_seconds: [1520, 1080, 240, 40, 0],
        power_zone_seconds: null,
        aerobic_te: 1.6,
        anaerobic_te: 0.4,
        raw_fit_available: false,
        updated_at: '2026-12-25T18:30:00Z',
      },
      streams: null,
    },
    {
      detail: {
        activity_id: '17823400105',
        source: 'fit_upload',
        sport: 'cycling',
        sub_sport: 'indoor_cycling',
        name: 'Over-Under Threshold Trainer 3x12',
        start_time: '2026-12-23T13:15:00Z',
        local_date: '2026-12-23',
        duration_sec: 3900,
        moving_time_sec: 3900,
        distance_m: 38_400,
        elevation_gain_m: 0,
        avg_hr_bpm: 154,
        max_hr_bpm: 176,
        avg_power_watts: 248,
        normalized_power_watts: 262,
        avg_pace_sec_per_km: null,
        avg_cadence: 92,
        calories: 960,
        training_load: 84.5,
        training_load_method: 'power_tss',
        strength_volume_kg: null,
        matched_plan_id: 'plan-gravel-2027',
        matched_session_id: 'sess-033',
        has_streams: true,
        description: 'Uploaded FIT file from smart trainer: 3 x 12 min alternating 95% / 105% FTP.',
        laps: buildLaps(3, 1300, 12_800, 154, 248, null, 92),
        hr_zone_seconds: [240, 960, 1120, 1290, 290],
        power_zone_seconds: [310, 820, 940, 1180, 480, 140, 30],
        aerobic_te: 3.8,
        anaerobic_te: 1.6,
        raw_fit_available: true,
        updated_at: '2026-12-23T14:40:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400105',
        durationSec: 3900,
        points: 55,
        baseHr: 138,
        hrAmplitude: 16,
        basePower: 248,
        powerAmplitude: 38,
        baseCadence: 92,
        baseSpeedMps: 9.85,
        baseAltitudeM: null,
        elevationGainM: 0,
        baseTempC: 20.5,
      }),
    },
    {
      detail: {
        activity_id: '17823400101',
        source: 'garmin_personal_api',
        sport: 'running',
        sub_sport: 'road_running',
        name: 'Boulder Creek Aerobic Z2',
        start_time: '2026-12-21T14:20:00Z',
        local_date: '2026-12-21',
        duration_sec: 3600,
        moving_time_sec: 3580,
        distance_m: 11_650,
        elevation_gain_m: 64,
        avg_hr_bpm: 136,
        max_hr_bpm: 147,
        avg_power_watts: 274,
        normalized_power_watts: 278,
        avg_pace_sec_per_km: 309.0,
        avg_cadence: 174,
        calories: 745,
        training_load: 52.0,
        training_load_method: 'hr_trimp',
        strength_volume_kg: null,
        matched_plan_id: 'plan-hm-2027',
        matched_session_id: 'sess-031',
        has_streams: true,
        description: 'Easy aerobic mileage keeping heart rate strictly inside Zone 2.',
        laps: buildLaps(4, 900, 2912.5, 136, 274, 309.0, 174),
        hr_zone_seconds: [320, 2860, 420, 0, 0],
        power_zone_seconds: [400, 2500, 620, 80, 0, 0, 0],
        aerobic_te: 3.1,
        anaerobic_te: 0.1,
        raw_fit_available: true,
        updated_at: '2026-12-21T15:30:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400101',
        durationSec: 3600,
        points: 50,
        baseHr: 128,
        hrAmplitude: 6,
        basePower: 274,
        powerAmplitude: 14,
        baseCadence: 174,
        baseSpeedMps: 3.24,
        baseAltitudeM: 1618,
        elevationGainM: 64,
        baseTempC: 3.0,
      }),
    },
    {
      detail: {
        activity_id: '17823400097',
        source: 'garmin_personal_api',
        sport: 'triathlon',
        sub_sport: 'brick',
        name: 'Indoor Bike-to-Run Brick Transition',
        start_time: '2026-12-19T16:00:00Z',
        local_date: '2026-12-19',
        duration_sec: 4500,
        moving_time_sec: 4410,
        distance_m: 34_200,
        elevation_gain_m: 45,
        avg_hr_bpm: 151,
        max_hr_bpm: 170,
        avg_power_watts: 230,
        normalized_power_watts: 238,
        avg_pace_sec_per_km: null,
        avg_cadence: 112,
        calories: 1020,
        training_load: 79.4,
        training_load_method: 'hr_trimp',
        strength_volume_kg: null,
        matched_plan_id: 'plan-tri-2027',
        matched_session_id: 'sess-028',
        has_streams: true,
        description: '55m tempo ride straight into 20m race-pace transition run.',
        laps: buildLaps(2, 2250, 17_100, 151, 230, null, 112),
        hr_zone_seconds: [200, 1300, 1950, 950, 100],
        power_zone_seconds: null,
        aerobic_te: 3.5,
        anaerobic_te: 0.9,
        raw_fit_available: true,
        updated_at: '2026-12-19T17:35:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400097',
        durationSec: 4500,
        points: 50,
        baseHr: 140,
        hrAmplitude: 10,
        basePower: 230,
        powerAmplitude: 25,
        baseCadence: 112,
        baseSpeedMps: 7.6,
        baseAltitudeM: 1620,
        elevationGainM: 45,
        baseTempC: 11.0,
      }),
    },
    {
      detail: {
        activity_id: '17823400092',
        source: 'garmin_personal_api',
        sport: 'other',
        sub_sport: 'hiking',
        name: 'Bear Peak Ridge Recovery Hike',
        start_time: '2026-12-17T15:40:00Z',
        local_date: '2026-12-17',
        duration_sec: 5820,
        moving_time_sec: 5400,
        distance_m: 11_100,
        elevation_gain_m: 840,
        avg_hr_bpm: 122,
        max_hr_bpm: 148,
        avg_power_watts: null,
        normalized_power_watts: null,
        avg_pace_sec_per_km: 524.3,
        avg_cadence: 114,
        calories: 790,
        training_load: 44.0,
        training_load_method: 'hr_trimp',
        strength_volume_kg: null,
        matched_plan_id: null,
        matched_session_id: null,
        has_streams: true,
        description: 'Active recovery hike in microspikes along Fern Canyon.',
        laps: buildLaps(3, 1940, 3700, 122, null, 524.3, 114),
        hr_zone_seconds: [2400, 2900, 520, 0, 0],
        power_zone_seconds: null,
        aerobic_te: 2.4,
        anaerobic_te: 0.0,
        raw_fit_available: true,
        updated_at: '2026-12-17T18:00:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400092',
        durationSec: 5820,
        points: 50,
        baseHr: 112,
        hrAmplitude: 10,
        basePower: null,
        powerAmplitude: 0,
        baseCadence: 114,
        baseSpeedMps: 1.9,
        baseAltitudeM: 1810,
        elevationGainM: 840,
        baseTempC: 1.5,
      }),
    },
    {
      detail: {
        activity_id: '17823400088',
        source: 'garmin_personal_api',
        sport: 'running',
        sub_sport: 'track_running',
        name: 'CU Track 8x800m VO2 Intervals',
        start_time: '2026-12-14T14:00:00Z',
        local_date: '2026-12-14',
        duration_sec: 3420,
        moving_time_sec: 3360,
        distance_m: 12_200,
        elevation_gain_m: 12,
        avg_hr_bpm: 164,
        max_hr_bpm: 186,
        avg_power_watts: 336,
        normalized_power_watts: 348,
        avg_pace_sec_per_km: 280.3,
        avg_cadence: 184,
        calories: 820,
        training_load: 88.0,
        training_load_method: 'hr_trimp',
        strength_volume_kg: null,
        matched_plan_id: 'plan-hm-2027',
        matched_session_id: 'sess-024',
        has_streams: true,
        description: '8 x 800m at 3:45/km with 200m jog recoveries.',
        laps: buildLaps(4, 855, 3050, 164, 336, 280.3, 184),
        hr_zone_seconds: [180, 560, 680, 1280, 720],
        power_zone_seconds: [140, 480, 620, 1020, 780, 290, 90],
        aerobic_te: 4.1,
        anaerobic_te: 2.3,
        raw_fit_available: true,
        updated_at: '2026-12-14T15:15:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400088',
        durationSec: 3420,
        points: 55,
        baseHr: 146,
        hrAmplitude: 19,
        basePower: 336,
        powerAmplitude: 42,
        baseCadence: 184,
        baseSpeedMps: 3.57,
        baseAltitudeM: 1655,
        elevationGainM: 12,
        baseTempC: 5.0,
      }),
    },
    {
      detail: {
        activity_id: '17823400081',
        source: 'garmin_personal_api',
        sport: 'cycling',
        sub_sport: 'road_cycling',
        name: 'Sunshine Canyon Endurance Loop',
        start_time: '2026-12-10T15:00:00Z',
        local_date: '2026-12-10',
        duration_sec: 7200,
        moving_time_sec: 7020,
        distance_m: 62_400,
        elevation_gain_m: 1120,
        avg_hr_bpm: 141,
        max_hr_bpm: 166,
        avg_power_watts: 212,
        normalized_power_watts: 229,
        avg_pace_sec_per_km: null,
        avg_cadence: 84,
        calories: 1580,
        training_load: 112.0,
        training_load_method: 'power_tss',
        strength_volume_kg: null,
        matched_plan_id: 'plan-gravel-2027',
        matched_session_id: 'sess-020',
        has_streams: true,
        description: 'Long aerobic mountain loop over Gold Hill and Sunshine Canyon.',
        laps: buildLaps(4, 1800, 15_600, 141, 212, null, 84),
        hr_zone_seconds: [600, 3900, 1980, 620, 100],
        power_zone_seconds: [840, 2940, 1740, 1120, 410, 120, 30],
        aerobic_te: 4.0,
        anaerobic_te: 0.6,
        raw_fit_available: true,
        updated_at: '2026-12-10T17:45:00Z',
      },
      streams: buildStreamSeries({
        activityId: '17823400081',
        durationSec: 7200,
        points: 60,
        baseHr: 128,
        hrAmplitude: 12,
        basePower: 212,
        powerAmplitude: 40,
        baseCadence: 84,
        baseSpeedMps: 8.67,
        baseAltitudeM: 1700,
        elevationGainM: 1120,
        baseTempC: 3.4,
      }),
    },
  ];
  return records;
}

function toSummary(detail: ActivityDetailResponse): ActivitySummary {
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
  };
}

/**
 * Creates a deterministic seeded `ActivitiesApi` double for `VITE_API_MODE=mock` and tests.
 */
export function createMockActivitiesApi(): ActivitiesApi {
  const records = createSeedRecords();
  let uploadCounter = 1;

  return {
    listActivities(params: ListActivitiesParams = {}): Promise<PaginatedActivitiesResponse> {
      const q = params.q?.trim().toLowerCase() ?? '';
      const filtered = records.filter(({ detail }) => {
        if (params.sport && detail.sport !== params.sport) {
          return false;
        }
        if (params.start_date && detail.local_date < params.start_date) {
          return false;
        }
        if (params.end_date && detail.local_date > params.end_date) {
          return false;
        }
        if (q) {
          const haystack = `${detail.name} ${detail.sub_sport ?? ''} ${detail.sport}`.toLowerCase();
          if (!haystack.includes(q)) {
            return false;
          }
        }
        return true;
      });

      const limit = Math.min(Math.max(params.limit ?? 20, 1), 100);
      const offset = params.cursor ? Number.parseInt(params.cursor, 10) : 0;
      const safeOffset = Number.isFinite(offset) && offset >= 0 ? offset : 0;
      const page = filtered.slice(safeOffset, safeOffset + limit);
      const nextOffset = safeOffset + page.length;
      const hasMore = nextOffset < filtered.length;

      return Promise.resolve({
        items: page.map((entry) => toSummary(entry.detail)),
        next_cursor: hasMore ? String(nextOffset) : null,
        has_more: hasMore,
        total_count: filtered.length,
      });
    },

    getActivity(activityId: string): Promise<ActivityDetailResponse> {
      const found = records.find((entry) => entry.detail.activity_id === activityId);
      if (!found) {
        return Promise.reject(
          new ApiProblemError({
            status: 404,
            problemType: 'urn:switchback:problem:not-found',
            title: 'Not Found',
            detail: `Activity ${activityId} was not found.`,
            instance: `/api/v1/telemetry/activities/${activityId}`,
            correlationId: 'mock-activity-404',
          }),
        );
      }
      return Promise.resolve(structuredClone(found.detail));
    },

    getActivityStreams(
      activityId: string,
      params: GetActivityStreamsParams = {},
    ): Promise<ActivityStreamsResponse> {
      const found = records.find((entry) => entry.detail.activity_id === activityId);
      if (!found || !found.streams) {
        return Promise.reject(
          new ApiProblemError({
            status: 404,
            problemType: 'urn:switchback:problem:not-found',
            title: 'Not Found',
            detail: `Streams for activity ${activityId} are not available.`,
            instance: `/api/v1/telemetry/activities/${activityId}/streams`,
            correlationId: 'mock-streams-404',
          }),
        );
      }
      const maxPoints = params.downsample_max_points ?? 500;
      const streams = structuredClone(found.streams);
      if (streams.sample_count > maxPoints && maxPoints >= 2) {
        const step = streams.sample_count / maxPoints;
        const pick = <T>(arr: readonly T[]): T[] => {
          const out: T[] = [];
          for (let i = 0; i < maxPoints; i += 1) {
            const idx = Math.min(arr.length - 1, Math.floor(i * step));
            const val = arr[idx];
            if (val !== undefined) {
              out.push(val);
            }
          }
          return out;
        };
        return Promise.resolve({
          activity_id: streams.activity_id,
          sample_count: maxPoints,
          original_sample_count: streams.original_sample_count,
          timestamps_sec: pick(streams.timestamps_sec),
          heart_rate_bpm: pick(streams.heart_rate_bpm),
          power_watts: pick(streams.power_watts),
          cadence: pick(streams.cadence),
          speed_mps: pick(streams.speed_mps),
          altitude_m: pick(streams.altitude_m),
          lat: pick(streams.lat),
          lon: pick(streams.lon),
          temperature_c: pick(streams.temperature_c),
        });
      }
      return Promise.resolve(streams);
    },

    uploadFit(payload: UploadFitParams): Promise<ActivityDetailResponse> {
      const validationError = validateFitFile(payload.file);
      if (validationError) {
        return Promise.reject(new Error(validationError));
      }

      const id = `fit-upload-${uploadCounter}`;
      uploadCounter += 1;
      const nowIso = '2026-12-31T10:15:00Z';
      const baseName = payload.file.name.replace(/\.(fit|zip)$/i, '') || 'Uploaded FIT Session';
      const displayName = payload.name?.trim() || baseName;

      const detail: ActivityDetailResponse = {
        activity_id: id,
        source: 'fit_upload',
        sport: 'running',
        sub_sport: 'trail_running',
        name: displayName,
        start_time: nowIso,
        local_date: '2026-12-31',
        duration_sec: 2820,
        moving_time_sec: 2790,
        distance_m: 9600,
        elevation_gain_m: 165,
        avg_hr_bpm: 152,
        max_hr_bpm: 171,
        avg_power_watts: 298,
        normalized_power_watts: 306,
        avg_pace_sec_per_km: 293.8,
        avg_cadence: 175,
        calories: 615,
        training_load: 61.2,
        training_load_method: 'hr_trimp',
        strength_volume_kg: null,
        matched_plan_id: null,
        matched_session_id: null,
        has_streams: true,
        description: `Imported from ${payload.file.name}`,
        laps: buildLaps(3, 940, 3200, 152, 298, 293.8, 175),
        hr_zone_seconds: [160, 820, 960, 740, 140],
        power_zone_seconds: [120, 640, 880, 790, 290, 80, 20],
        aerobic_te: 3.3,
        anaerobic_te: 0.9,
        raw_fit_available: true,
        updated_at: nowIso,
      };

      const streams = buildStreamSeries({
        activityId: id,
        durationSec: 2820,
        points: 48,
        baseHr: 138,
        hrAmplitude: 13,
        basePower: 298,
        powerAmplitude: 28,
        baseCadence: 175,
        baseSpeedMps: 3.4,
        baseAltitudeM: 1640,
        elevationGainM: 165,
        baseTempC: 7.0,
      });

      records.unshift({ detail, streams });
      return Promise.resolve(structuredClone(detail));
    },
  };
}
