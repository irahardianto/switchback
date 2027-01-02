import { ApiProblemError } from '@/lib/apiClient';
import { CreateLifeEventRequestSchema, UpdateLifeEventRequestSchema } from '../types';
import type {
  ActiveLifeEventSummary,
  CreateLifeEventRequest,
  CreateLifeEventResponse,
  DailyWellnessItem,
  LifeEvent,
  LifeEventListResponse,
  ListLifeEventsParams,
  ReadinessOverview,
  ReadinessStatus,
  ReadinessTrendPoint,
  ReadinessTrendsResponse,
  UpdateLifeEventRequest,
  WellnessQueryParams,
  WellnessResponse,
} from '../types';
import type { ComparisonsQueryParams, TrainingComparisonsResponse } from '../comparisonsTypes';
import type { ReadinessApi } from './index';
import { buildMockComparisonsResponse } from './mockComparisons';

const ANCHOR_DATE = '2026-12-31';
const TOTAL_SEED_DAYS = 90;

interface TailOffset {
  readonly hrv: number;
  readonly rhr: number;
  readonly sleepMin: number;
  readonly sleepScore: number;
  readonly bb: number;
  readonly stress: number;
  readonly spo2: number;
  readonly ctl: number;
  readonly atl: number;
  readonly load: number;
  readonly score: number;
}

interface SeedDayBundle {
  readonly trend: ReadinessTrendPoint;
  readonly wellness: DailyWellnessItem;
}

// Explicit final 7-day overload + red-eye travel curve culminating in exact contract values on 2026-12-31.
const TAIL_OFFSETS: readonly TailOffset[] = [
  {
    hrv: 60.2,
    rhr: 50,
    sleepMin: 430,
    sleepScore: 81,
    bb: 82,
    stress: 26,
    spo2: 97.6,
    ctl: 56.1,
    atl: 66.2,
    load: 74.0,
    score: 78,
  },
  {
    hrv: 57.5,
    rhr: 51,
    sleepMin: 410,
    sleepScore: 76,
    bb: 77,
    stress: 29,
    spo2: 97.4,
    ctl: 56.5,
    atl: 69.0,
    load: 82.0,
    score: 72,
  },
  {
    hrv: 55.1,
    rhr: 51,
    sleepMin: 395,
    sleepScore: 73,
    bb: 73,
    stress: 32,
    spo2: 97.3,
    ctl: 57.0,
    atl: 72.4,
    load: 88.5,
    score: 68,
  },
  {
    hrv: 52.8,
    rhr: 52,
    sleepMin: 360,
    sleepScore: 69,
    bb: 68,
    stress: 35,
    spo2: 97.0,
    ctl: 57.4,
    atl: 75.8,
    load: 78.0,
    score: 63,
  },
  {
    hrv: 50.4,
    rhr: 53,
    sleepMin: 340,
    sleepScore: 65,
    bb: 64,
    stress: 38,
    spo2: 96.8,
    ctl: 57.8,
    atl: 78.6,
    load: 68.5,
    score: 58,
  },
  {
    hrv: 48.6,
    rhr: 54,
    sleepMin: 332,
    sleepScore: 63,
    bb: 61,
    stress: 40,
    spo2: 96.6,
    ctl: 58.1,
    atl: 80.8,
    load: 64.0,
    score: 55,
  },
  {
    hrv: 47.2,
    rhr: 55,
    sleepMin: 318,
    sleepScore: 61,
    bb: 58,
    stress: 42,
    spo2: 96.4,
    ctl: 58.4,
    atl: 82.9,
    load: 68.5,
    score: 52,
  },
];

function addDaysIso(isoDate: string, deltaDays: number): string {
  const date = new Date(`${isoDate}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() + deltaDays);
  return date.toISOString().slice(0, 10);
}

function round1(value: number): number {
  return Math.round(value * 10) / 10;
}

function round2(value: number): number {
  return Math.round(value * 100) / 100;
}

function classifyStatus(score: number): ReadinessStatus {
  if (score >= 70) return 'balanced';
  if (score >= 45) return 'caution';
  return 'overreaching';
}

function computeDayMetrics(i: number, tail: TailOffset | undefined): TailOffset {
  if (tail) {
    return tail;
  }
  const ctl = round1(41.5 + (i / TOTAL_SEED_DAYS) * 14.5);
  return {
    hrv: 59.0 + Math.sin(i * 0.45) * 3.8 + (i / TOTAL_SEED_DAYS) * 2.2,
    rhr: Math.round(50 - (i / TOTAL_SEED_DAYS) * 0.6 + Math.cos(i * 0.5) * 1.1),
    sleepMin: Math.round(432 + Math.sin(i * 0.7) * 24),
    sleepScore: Math.round(80 + Math.sin(i * 0.7) * 6),
    bb: Math.round(82 + Math.sin(i * 0.6) * 7),
    stress: Math.round(27 + Math.cos(i * 0.55) * 5),
    spo2: round1(97.5 + Math.sin(i * 0.3) * 0.4),
    ctl,
    atl: round1(ctl * (0.98 + Math.sin(i * 0.35) * 0.14)),
    load: round1(Math.max(18, 48 + Math.sin(i * 0.9) * 26)),
    score: Math.round(79 + Math.sin(i * 0.4) * 8),
  };
}

function buildSeedDay(startDate: string, i: number): SeedDayBundle {
  const date = addDaysIso(startDate, i);
  const tailIndex = i - (TOTAL_SEED_DAYS - TAIL_OFFSETS.length);
  const m = computeDayMetrics(i, tailIndex >= 0 ? TAIL_OFFSETS[tailIndex] : undefined);
  const hrvRounded = round1(m.hrv);
  const deepMin = Math.round(m.sleepMin * 0.16);
  const remMin = Math.round(m.sleepMin * 0.21);

  return {
    trend: {
      date,
      readiness_score: m.score,
      status: classifyStatus(m.score),
      ctl: m.ctl,
      atl: m.atl,
      tsb: round1(m.ctl - m.atl),
      acwr: round2(m.atl / Math.max(m.ctl, 1)),
      daily_load: m.load,
      hrv_ms: hrvRounded,
      hrv_baseline_7d_ms: 54.1,
      hrv_baseline_30d_ms: 58.4,
      resting_hr_bpm: m.rhr,
      sleep_duration_min: m.sleepMin,
      stress_avg: m.stress,
    },
    wellness: {
      date,
      sleep_duration_min: m.sleepMin,
      sleep_score: m.sleepScore,
      deep_sleep_min: deepMin,
      rem_sleep_min: remMin,
      light_sleep_min: Math.max(0, m.sleepMin - deepMin - remMin),
      awake_min: tailIndex === 6 ? 34 : 18 + (i % 10),
      hrv_overnight_ms: hrvRounded,
      hrv_status: hrvRounded < 52 ? 'low' : 'balanced',
      resting_hr_bpm: m.rhr,
      body_battery_charged: Math.max(35, m.bb - 6),
      body_battery_drained: Math.max(30, Math.round(m.load * 0.72)),
      body_battery_morning: m.bb,
      stress_avg: m.stress,
      spo2_avg_pct: m.spo2,
      steps: 7800 + ((i * 733) % 4800),
      hydration_ml: 2100 + ((i * 150) % 700),
      weight_kg: round1(72.8 - (i / TOTAL_SEED_DAYS) * 0.4),
      vo2_max_running: round1(52.3 + (i / TOTAL_SEED_DAYS) * 0.9),
      vo2_max_cycling: round1(54.2 + (i / TOTAL_SEED_DAYS) * 0.8),
      fitness_age: 29,
    },
  };
}

function windowMeanHrv(bundles: readonly SeedDayBundle[], endIdx: number, days: number): number {
  const slice = bundles.slice(Math.max(0, endIdx - (days - 1)), endIdx + 1);
  return round1(slice.reduce((sum, entry) => sum + (entry.trend.hrv_ms ?? 0), 0) / slice.length);
}

/**
 * Generates deterministic 90-day multi-week athlete physiology & load history ending on 2026-12-31.
 */
function buildSeededHistory(): readonly SeedDayBundle[] {
  const startDate = addDaysIso(ANCHOR_DATE, -(TOTAL_SEED_DAYS - 1));
  const bundles = Array.from({ length: TOTAL_SEED_DAYS }, (_, i) => buildSeedDay(startDate, i));
  return bundles.map((bundle, idx) => {
    const isLast = idx === bundles.length - 1;
    return {
      trend: {
        ...bundle.trend,
        hrv_baseline_7d_ms: isLast ? 54.1 : windowMeanHrv(bundles, idx, 7),
        hrv_baseline_30d_ms: isLast ? 58.4 : windowMeanHrv(bundles, idx, 30),
      },
      wellness: bundle.wellness,
    };
  });
}

function createInitialLifeEvents(): LifeEvent[] {
  return [
    {
      event_id: 'evt-001',
      kind: 'travel',
      title: 'Red-eye flight to Denver',
      start_date: '2026-12-30',
      end_date: '2026-12-31',
      severity: 'moderate',
      notes: 'Overnight flight, 4.5h sleep in cabin',
      created_at: '2026-12-31T08:15:00Z',
      updated_at: '2026-12-31T08:15:00Z',
    },
    {
      event_id: 'evt-002',
      kind: 'high_work_stress',
      title: 'Q4 production release week',
      start_date: '2026-12-22',
      end_date: '2026-12-24',
      severity: 'low',
      notes: 'Longer desk hours; kept morning runs aerobic.',
      created_at: '2026-12-22T18:00:00Z',
      updated_at: '2026-12-22T18:00:00Z',
    },
  ];
}

function toActiveSummary(event: LifeEvent): ActiveLifeEventSummary {
  return {
    event_id: event.event_id,
    kind: event.kind,
    title: event.title,
    start_date: event.start_date,
    end_date: event.end_date,
    severity: event.severity,
  };
}

function eventNotFoundError(eventId: string, correlationId: string): ApiProblemError {
  return new ApiProblemError({
    status: 404,
    problemType: 'urn:switchback:problem:not-found',
    title: 'Not Found',
    detail: `Life event ${eventId} not found.`,
    instance: `/api/v1/readiness/life-events/${eventId}`,
    correlationId,
  });
}

function mergeLifeEventPatch(existing: LifeEvent, patch: UpdateLifeEventRequest): LifeEvent {
  const next = { ...existing };
  for (const [key, value] of Object.entries(patch)) {
    if (value !== undefined) {
      (next as Record<string, unknown>)[key] = value;
    }
  }
  return { ...next, updated_at: new Date().toISOString() };
}

function matchesLifeEventFilter(evt: LifeEvent, params?: ListLifeEventsParams): boolean {
  const end = evt.end_date ?? evt.start_date;
  if (params?.active_only && (evt.start_date > ANCHOR_DATE || ANCHOR_DATE > end)) {
    return false;
  }
  if (params?.start_date && end < params.start_date) {
    return false;
  }
  if (params?.end_date && evt.start_date > params.end_date) {
    return false;
  }
  return true;
}

class MockReadinessApi implements ReadinessApi {
  private readonly history = buildSeededHistory();
  private lifeEvents: LifeEvent[] = createInitialLifeEvents();
  private nextEventSeq = 3;

  private activeEventsForDate(targetDate: string): ActiveLifeEventSummary[] {
    return this.lifeEvents
      .filter(
        (evt) => evt.start_date <= targetDate && targetDate <= (evt.end_date ?? evt.start_date),
      )
      .map(toActiveSummary);
  }

  private buildOverview(targetDate = ANCHOR_DATE): ReadinessOverview {
    const active = this.activeEventsForDate(targetDate);
    const score = Math.max(25, 52 - Math.max(0, active.length - 1) * 4);
    return {
      date: targetDate,
      score,
      status: classifyStatus(score),
      training_load: { ctl: 58.4, atl: 82.9, tsb: -24.5, acwr: 1.42, acwr_zone: 'elevated' },
      signals: {
        hrv_ms: 47.2,
        hrv_baseline_7d_ms: 54.1,
        hrv_baseline_30d_ms: 58.4,
        hrv_delta_pct: -19.2,
        resting_hr_bpm: 55,
        resting_hr_baseline_30d: 50.2,
        resting_hr_delta_bpm: 4.8,
        sleep_duration_min: 318,
        sleep_debt_hours_7d: 4.6,
        body_battery_morning: 58,
        stress_avg: 42,
      },
      triage: {
        decision_layer: 'jev',
        overtraining_risk: 0.78,
        missed_key_session: 0.12,
        schedule_conflict: 0.22,
        recommended_action: score < 45 ? 'swap_rest' : 'downgrade_today',
        confidence: 0.86,
        session_readiness_fit: 1.4,
      },
      active_life_events: active,
      factors: [
        {
          code: 'hrv_suppression',
          impact: -18,
          summary: 'HRV 19.2% below 30-day baseline (47.2 vs 58.4 ms)',
        },
        {
          code: 'sleep_debt',
          impact: -14,
          summary: '5.3h sleep last night; 4.6h cumulative 7-day debt',
        },
        { code: 'high_acwr', impact: -12, summary: 'ACWR at 1.42 (elevated fatigue ramp)' },
        {
          code: 'rhr_elevation',
          impact: -6,
          summary: 'Resting HR +4.8 bpm above 30-day baseline (55 vs 50.2 bpm)',
        },
      ],
      pending_proposal_count: 1,
      computed_at: '2026-12-31T08:10:03Z',
    };
  }

  getOverview(date?: string): Promise<ReadinessOverview> {
    return Promise.resolve(this.buildOverview(date ?? ANCHOR_DATE));
  }

  getTrends(days = 30): Promise<ReadinessTrendsResponse> {
    const clamped = Math.min(Math.max(7, days), this.history.length);
    const points = this.history.slice(-clamped).map((entry) => ({ ...entry.trend }));
    return Promise.resolve({
      days: clamped,
      start_date: points[0]?.date ?? ANCHOR_DATE,
      end_date: points[points.length - 1]?.date ?? ANCHOR_DATE,
      points,
    });
  }

  getWellness(params?: WellnessQueryParams): Promise<WellnessResponse> {
    const endDate = params?.end_date ?? ANCHOR_DATE;
    const startDate = params?.start_date ?? addDaysIso(endDate, -29);
    const items = this.history
      .map((entry) => entry.wellness)
      .filter((item) => item.date >= startDate && item.date <= endDate)
      .map((item) => ({ ...item }));
    const count = Math.max(1, items.length);
    const avg = (pick: (item: DailyWellnessItem) => number | null): number =>
      round1(items.reduce((sum, item) => sum + (pick(item) ?? 0), 0) / count);

    return Promise.resolve({
      start_date: items[0]?.date ?? startDate,
      end_date: items[items.length - 1]?.date ?? endDate,
      items,
      averages: {
        sleep_duration_min: avg((i) => i.sleep_duration_min),
        hrv_overnight_ms: avg((i) => i.hrv_overnight_ms),
        resting_hr_bpm: avg((i) => i.resting_hr_bpm),
        stress_avg: avg((i) => i.stress_avg),
      },
    });
  }

  getComparisons(params?: ComparisonsQueryParams): Promise<TrainingComparisonsResponse> {
    return Promise.resolve(buildMockComparisonsResponse(params));
  }

  listLifeEvents(params?: ListLifeEventsParams): Promise<LifeEventListResponse> {
    const filtered = this.lifeEvents
      .filter((evt) => matchesLifeEventFilter(evt, params))
      .toSorted((a, b) => b.start_date.localeCompare(a.start_date))
      .map((evt) => ({ ...evt }));
    return Promise.resolve({ items: filtered });
  }

  createLifeEvent(payload: CreateLifeEventRequest): Promise<CreateLifeEventResponse> {
    const validated = CreateLifeEventRequestSchema.parse(payload);
    const now = new Date().toISOString();
    const event: LifeEvent = {
      event_id: `evt-${String(this.nextEventSeq).padStart(3, '0')}`,
      kind: validated.kind,
      title: validated.title,
      start_date: validated.start_date,
      end_date: validated.end_date ?? null,
      severity: validated.severity,
      notes: validated.notes ?? null,
      created_at: now,
      updated_at: now,
    };
    this.nextEventSeq += 1;
    this.lifeEvents = [event, ...this.lifeEvents];
    return Promise.resolve({
      event: { ...event },
      readiness_score: this.buildOverview(ANCHOR_DATE).score,
      proposal_id: validated.evaluate_proposals ? 'prop-001' : null,
    });
  }

  updateLifeEvent(eventId: string, payload: UpdateLifeEventRequest): Promise<LifeEvent> {
    const validated = UpdateLifeEventRequestSchema.parse(payload);
    const existing = this.lifeEvents.find((evt) => evt.event_id === eventId);
    if (!existing) {
      return Promise.reject(eventNotFoundError(eventId, 'mock-life-event-404'));
    }
    const updated = mergeLifeEventPatch(existing, validated);
    this.lifeEvents = this.lifeEvents.map((evt) => (evt.event_id === eventId ? updated : evt));
    return Promise.resolve({ ...updated });
  }

  deleteLifeEvent(eventId: string): Promise<void> {
    if (!this.lifeEvents.some((evt) => evt.event_id === eventId)) {
      return Promise.reject(eventNotFoundError(eventId, 'mock-life-event-delete-404'));
    }
    this.lifeEvents = this.lifeEvents.filter((evt) => evt.event_id !== eventId);
    return Promise.resolve();
  }
}

/**
 * Creates a deterministic seeded `ReadinessApi` double for `VITE_API_MODE=mock` and Vitest specs.
 */
export function createMockReadinessApi(): ReadinessApi {
  return new MockReadinessApi();
}
