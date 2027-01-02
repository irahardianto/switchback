import { z } from 'zod';
import { ActivitySportSchema } from '../types';
import type { ActivityDetailResponse, ActivityLap, ActivityStreamsResponse } from '../types';
import rawSeedTuples from './mockSeedData.json';

/** Paired detail and optional telemetry streams record for mock API seeding. */
export interface SeedActivityRecord {
  readonly detail: ActivityDetailResponse;
  readonly streams: ActivityStreamsResponse | null;
}

/** Input parameters for generating synthetic telemetry stream series. */
export interface StreamSeriesParams {
  readonly activityId: string;
  readonly durationSec: number;
  readonly points: number;
  readonly baseHr: number;
  readonly hrAmplitude: number;
  readonly basePower: number | null;
  readonly powerAmplitude: number;
  readonly baseCadence: number | null;
  readonly baseSpeedMps: number | null;
  readonly baseAltitudeM: number | null;
  readonly elevationGainM: number;
  readonly baseTempC: number | null;
}

/** Input parameters for generating synthetic lap summaries. */
export interface BuildLapsParams {
  readonly count: number;
  readonly lapDuration: number;
  readonly lapDistance: number | null;
  readonly avgHr: number | null;
  readonly avgPower: number | null;
  readonly avgPace: number | null;
  readonly avgCadence: number | null;
}

const StreamTupleSchema = z.tuple([
  z.number(),
  z.number(),
  z.number(),
  z.number().nullable(),
  z.number(),
  z.number().nullable(),
  z.number().nullable(),
  z.number().nullable(),
]);

const ActivityTupleSchema = z.tuple([
  z.string(),
  z.string(),
  ActivitySportSchema,
  z.string(),
  z.string(),
  z.string(),
  z.string(),
  z.string(),
  z.number(),
  z.number(),
  z.number().nullable(),
  z.number().nullable(),
  z.number(),
  z.number(),
  z.number().nullable(),
  z.number().nullable(),
  z.number().nullable(),
  z.number().nullable(),
  z.number(),
  z.number(),
  z.string().nullable(),
  z.number().nullable(),
  z.string().nullable(),
  z.string().nullable(),
  z.string(),
  z.number(),
  z.array(z.number()),
  z.array(z.number()).nullable(),
  z.number(),
  z.number(),
  z.boolean(),
  StreamTupleSchema.nullable(),
]);

type ActivityTuple = z.infer<typeof ActivityTupleSchema>;

const SEED_TUPLES: readonly ActivityTuple[] = z.array(ActivityTupleSchema).parse(rawSeedTuples);

function optionalRounded(base: number | null, offset: number): number | null {
  return base !== null ? Math.round(base + offset) : null;
}

function optionalFixed(base: number | null, offset: number, digits: number): number | null {
  return base !== null ? Number((base + offset).toFixed(digits)) : null;
}

interface StreamSample {
  readonly timeSec: number;
  readonly hr: number;
  readonly power: number | null;
  readonly cadence: number | null;
  readonly speed: number | null;
  readonly altitude: number | null;
  readonly lat: number | null;
  readonly lon: number | null;
  readonly temp: number | null;
}

function computeStreamSample(params: StreamSeriesParams, progress: number): StreamSample {
  const wave = Math.sin(progress * Math.PI * 4);
  const surge = Math.sin(progress * Math.PI * 10);
  const baseAltitudeM = params.baseAltitudeM;
  const hasAltitude = baseAltitudeM !== null;
  return {
    timeSec: Math.round(progress * params.durationSec),
    hr: Math.round(params.baseHr + progress * 14 + wave * params.hrAmplitude),
    power:
      params.basePower !== null
        ? Math.max(80, Math.round(params.basePower + surge * params.powerAmplitude))
        : null,
    cadence: optionalRounded(params.baseCadence, Math.cos(progress * Math.PI * 6) * 4),
    speed: optionalFixed(params.baseSpeedMps, wave * 0.28 + surge * 0.12, 2),
    altitude:
      baseAltitudeM !== null
        ? Number((baseAltitudeM + Math.sin(progress * Math.PI) * params.elevationGainM).toFixed(1))
        : null,
    lat: hasAltitude ? Number((39.981 + progress * 0.018).toFixed(5)) : null,
    lon: hasAltitude ? Number((-105.271 + progress * 0.015).toFixed(5)) : null,
    temp: optionalFixed(params.baseTempC, -progress * 1.2, 1),
  };
}

/** Builds deterministic multi-channel telemetry streams for a mock activity. */
export function buildStreamSeries(params: StreamSeriesParams): ActivityStreamsResponse {
  const samples: StreamSample[] = [];
  for (let i = 0; i < params.points; i += 1) {
    const progress = params.points <= 1 ? 0 : i / (params.points - 1);
    samples.push(computeStreamSample(params, progress));
  }
  return {
    activity_id: params.activityId,
    sample_count: params.points,
    original_sample_count: params.durationSec,
    timestamps_sec: samples.map((s) => s.timeSec),
    heart_rate_bpm: samples.map((s) => s.hr),
    power_watts: samples.map((s) => s.power),
    cadence: samples.map((s) => s.cadence),
    speed_mps: samples.map((s) => s.speed),
    altitude_m: samples.map((s) => s.altitude),
    lat: samples.map((s) => s.lat),
    lon: samples.map((s) => s.lon),
    temperature_c: samples.map((s) => s.temp),
  };
}

/** Builds synthetic activity lap rows from a named parameter object. */
export function buildLaps(params: BuildLapsParams): ActivityLap[] {
  const laps: ActivityLap[] = [];
  for (let i = 0; i < params.count; i += 1) {
    const delta = i % 2 === 0 ? -3 : 4;
    laps.push({
      lap_number: i + 1,
      start_offset_sec: i * params.lapDuration,
      duration_sec: params.lapDuration,
      distance_m: params.lapDistance,
      avg_hr_bpm: optionalRounded(params.avgHr, delta),
      avg_power_watts: optionalRounded(params.avgPower, delta * 3),
      avg_pace_sec_per_km: optionalFixed(params.avgPace, -delta * 1.1, 1),
      avg_cadence: params.avgCadence,
    });
  }
  return laps;
}

function hydrateStreams(row: ActivityTuple): ActivityStreamsResponse | null {
  const cfg = row[31];
  if (!cfg) return null;
  return buildStreamSeries({
    activityId: row[0],
    durationSec: row[8],
    points: cfg[0],
    baseHr: cfg[1],
    hrAmplitude: cfg[2],
    basePower: cfg[3],
    powerAmplitude: cfg[4],
    baseCadence: row[17],
    baseSpeedMps: cfg[5],
    baseAltitudeM: cfg[6],
    elevationGainM: row[11] ?? 0,
    baseTempC: cfg[7],
  });
}

function hydrateLaps(row: ActivityTuple): ActivityLap[] {
  const lapCount = row[25];
  if (lapCount <= 0) return [];
  const distanceM = row[10];
  return buildLaps({
    count: lapCount,
    lapDuration: row[8] / lapCount,
    lapDistance: distanceM !== null ? distanceM / lapCount : null,
    avgHr: row[12],
    avgPower: row[14],
    avgPace: row[16],
    avgCadence: row[17],
  });
}

function hydrateRecord(row: ActivityTuple): SeedActivityRecord {
  const streams = hydrateStreams(row);
  return {
    detail: {
      activity_id: row[0],
      source: row[1],
      sport: row[2],
      sub_sport: row[3],
      name: row[4],
      start_time: row[6],
      local_date: row[5],
      duration_sec: row[8],
      moving_time_sec: row[9],
      distance_m: row[10],
      elevation_gain_m: row[11],
      avg_hr_bpm: row[12],
      max_hr_bpm: row[13],
      avg_power_watts: row[14],
      normalized_power_watts: row[15],
      avg_pace_sec_per_km: row[16],
      avg_cadence: row[17],
      calories: row[18],
      training_load: row[19],
      training_load_method: row[20],
      strength_volume_kg: row[21],
      matched_plan_id: row[22],
      matched_session_id: row[23],
      has_streams: streams !== null,
      description: row[24],
      laps: hydrateLaps(row),
      hr_zone_seconds: [...row[26]],
      power_zone_seconds: row[27] ? [...row[27]] : null,
      aerobic_te: row[28],
      anaerobic_te: row[29],
      raw_fit_available: row[30],
      fit_parsed: row[30],
      updated_at: row[7],
    },
    streams,
  };
}

function createSummaryOnlySeedRecord(): SeedActivityRecord {
  return {
    detail: {
      activity_id: '17823400075',
      source: 'garmin_personal_api',
      sport: 'running',
      sub_sport: 'road_running',
      name: 'Cherry Creek Steady Progression',
      start_time: '2026-11-28T14:00:00Z',
      local_date: '2026-11-28',
      duration_sec: 3300,
      moving_time_sec: 3260,
      distance_m: 11200,
      elevation_gain_m: 95,
      avg_hr_bpm: 151,
      max_hr_bpm: 171,
      avg_power_watts: 292,
      normalized_power_watts: null,
      avg_pace_sec_per_km: 294.6,
      avg_cadence: 178,
      calories: 710,
      training_load: 64.0,
      training_load_method: 'hr_trimp',
      strength_volume_kg: null,
      matched_plan_id: null,
      matched_session_id: null,
      has_streams: false,
      fit_parsed: false,
      description: 'Summary synced from historical backfill — FIT telemetry parses on demand.',
      laps: [],
      hr_zone_seconds: null,
      power_zone_seconds: null,
      aerobic_te: 3.2,
      anaerobic_te: 0.7,
      raw_fit_available: false,
      updated_at: '2026-11-28T15:10:00Z',
    },
    streams: null,
  };
}

/** Synthesizes streams, laps, and zone distributions when mock lazy FIT parsing hydrates a summary activity. */
export function hydrateMockFitEnrichment(detail: ActivityDetailResponse): SeedActivityRecord {
  const streams = buildStreamSeries({
    activityId: detail.activity_id,
    durationSec: detail.duration_sec,
    points: 48,
    baseHr: detail.avg_hr_bpm ?? 145,
    hrAmplitude: 12,
    basePower: detail.avg_power_watts,
    powerAmplitude: 24,
    baseCadence: detail.avg_cadence,
    baseSpeedMps:
      detail.distance_m !== null && detail.duration_sec > 0
        ? detail.distance_m / detail.duration_sec
        : 3.2,
    baseAltitudeM: detail.elevation_gain_m !== null && detail.elevation_gain_m > 0 ? 1620 : null,
    elevationGainM: detail.elevation_gain_m ?? 0,
    baseTempC: 8.5,
  });
  const lapCount = 4;
  const laps = buildLaps({
    count: lapCount,
    lapDuration: detail.duration_sec / lapCount,
    lapDistance: detail.distance_m !== null ? detail.distance_m / lapCount : null,
    avgHr: detail.avg_hr_bpm,
    avgPower: detail.avg_power_watts,
    avgPace: detail.avg_pace_sec_per_km,
    avgCadence: detail.avg_cadence,
  });
  const d = detail.duration_sec;
  const hrZones = [0.1, 0.34, 0.32, 0.19, 0.05].map((share) => Math.round(d * share));
  const powerZones =
    detail.avg_power_watts !== null
      ? [0.08, 0.25, 0.28, 0.24, 0.1, 0.04, 0.01].map((share) => Math.round(d * share))
      : null;

  return {
    detail: {
      ...detail,
      has_streams: true,
      fit_parsed: true,
      raw_fit_available: true,
      laps,
      hr_zone_seconds: hrZones,
      power_zone_seconds: powerZones,
      normalized_power_watts:
        detail.normalized_power_watts ??
        (detail.avg_power_watts !== null ? Math.round(detail.avg_power_watts * 1.04) : null),
      updated_at: new Date().toISOString(),
    },
    streams,
  };
}

/** Returns a fresh mutable list of seeded activity records for the mock adapter. */
export function createSeedRecords(): SeedActivityRecord[] {
  return [...SEED_TUPLES.map(hydrateRecord), createSummaryOnlySeedRecord()];
}

/** Creates a synthetic record representing a newly uploaded FIT file. */
export function createUploadedActivityRecord(
  id: string,
  fileName: string,
  displayName: string,
): SeedActivityRecord {
  const nowIso = '2026-12-31T10:15:00Z';
  return hydrateRecord([
    id,
    'fit_upload',
    'running',
    'trail_running',
    displayName,
    '2026-12-31',
    nowIso,
    nowIso,
    2820,
    2790,
    9600,
    165,
    152,
    171,
    298,
    306,
    293.8,
    175,
    615,
    61.2,
    'hr_trimp',
    null,
    null,
    null,
    `Imported from ${fileName}`,
    3,
    [160, 820, 960, 740, 140],
    [120, 640, 880, 790, 290, 80, 20],
    3.3,
    0.9,
    true,
    [48, 138, 13, 298, 28, 3.4, 1640, 7.0],
  ]);
}
