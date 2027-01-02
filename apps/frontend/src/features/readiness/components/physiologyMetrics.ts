import type { GlossaryTermId } from '@/features/glossary';
import { formatDelta, formatMinutesCompact } from '@/lib/format';
import type {
  DailyWellnessItem,
  ReadinessOverview,
  ReadinessTrendPoint,
  UiDeltaDirection,
  UiDeltaTone,
} from '../types';

/** Optional visibility flags controlling which physiology KPI cards render. */
export interface VisiblePhysiologyFlags {
  readonly hrv?: boolean | undefined;
  readonly resting_hr?: boolean | undefined;
  readonly sleep?: boolean | undefined;
  readonly body_battery?: boolean | undefined;
  readonly stress?: boolean | undefined;
  readonly spo2?: boolean | undefined;
}

/** Display model for a single physiology KPI and sparkline card. */
export interface TrendCardModel {
  readonly id: string;
  readonly label: string;
  readonly glossaryTermId: GlossaryTermId;
  readonly value: string;
  readonly unit?: string | undefined;
  readonly delta?: string | undefined;
  readonly deltaTone: UiDeltaTone;
  readonly deltaDirection: UiDeltaDirection;
  readonly baselineNote?: string | undefined;
  readonly values: readonly number[];
  readonly baseline?: number | undefined;
  readonly color: string;
  readonly ariaLabel: string;
}

/** Inputs required to construct visible physiology trend cards. */
export interface BuildPhysiologyCardsInput {
  readonly overview: ReadinessOverview | null;
  readonly trendPoints: readonly ReadinessTrendPoint[];
  readonly wellnessItems: readonly DailyWellnessItem[];
  readonly visibleMetrics?: VisiblePhysiologyFlags | undefined;
}

type CardContext = {
  readonly sig: ReadinessOverview['signals'] | undefined;
  readonly latest: DailyWellnessItem | null;
  readonly trendPoints: readonly ReadinessTrendPoint[];
  readonly wellnessItems: readonly DailyWellnessItem[];
};

function collectFinite<T>(items: readonly T[], pick: (item: T) => number | null): number[] {
  return items.map(pick).filter((v): v is number => v !== null && Number.isFinite(v));
}

function directionFromDelta(delta: number | null): UiDeltaDirection {
  if (delta === null || delta === 0) return 'flat';
  return delta > 0 ? 'up' : 'down';
}

function toneBelow(val: number | null, restMax: number, cautionMax: number): UiDeltaTone {
  if (val === null) return 'neutral';
  if (val <= restMax) return 'rest';
  return val <= cautionMax ? 'caution' : 'ready';
}

function toneAbove(val: number | null, restMin: number, cautionMin: number): UiDeltaTone {
  if (val === null) return 'neutral';
  if (val >= restMin) return 'rest';
  return val >= cautionMin ? 'caution' : 'ready';
}

function buildHrvCard(ctx: CardContext): TrendCardModel {
  const vals = collectFinite(ctx.trendPoints, (p) => p.hrv_ms);
  const current = ctx.sig?.hrv_ms ?? ctx.latest?.hrv_overnight_ms ?? null;
  const delta = ctx.sig?.hrv_delta_pct ?? null;
  const base30 = ctx.sig?.hrv_baseline_30d_ms ?? null;
  return {
    id: 'hrv',
    label: 'HRV (Overnight)',
    glossaryTermId: 'hrv',
    value: current !== null ? current.toFixed(1) : '—',
    unit: 'ms',
    delta: delta !== null ? formatDelta(delta, 1, '%') : undefined,
    deltaTone: toneBelow(delta, -15, -8),
    deltaDirection: directionFromDelta(delta),
    baselineNote: base30 !== null ? `vs 30d ${base30.toFixed(1)} ms` : undefined,
    values: vals,
    baseline: base30 ?? undefined,
    color: 'var(--series-hrv)',
    ariaLabel: `HRV trend across ${vals.length} days, latest ${current !== null ? `${current.toFixed(1)} ms` : 'unavailable'}`,
  };
}

function buildRhrCard(ctx: CardContext): TrendCardModel {
  const vals = collectFinite(ctx.trendPoints, (p) => p.resting_hr_bpm);
  const current = ctx.sig?.resting_hr_bpm ?? ctx.latest?.resting_hr_bpm ?? null;
  const delta = ctx.sig?.resting_hr_delta_bpm ?? null;
  const base30 = ctx.sig?.resting_hr_baseline_30d ?? null;
  return {
    id: 'resting_hr',
    label: 'Resting HR',
    glossaryTermId: 'rhr',
    value: current !== null ? String(Math.round(current)) : '—',
    unit: 'bpm',
    delta: delta !== null ? formatDelta(delta, 1, ' bpm') : undefined,
    deltaTone: toneAbove(delta, 5, 3),
    deltaDirection: directionFromDelta(delta),
    baselineNote: base30 !== null ? `vs 30d ${base30.toFixed(1)} bpm` : undefined,
    values: vals,
    baseline: base30 ?? undefined,
    color: 'var(--series-rhr)',
    ariaLabel: `Resting heart rate trend across ${vals.length} days, latest ${current !== null ? `${Math.round(current)} bpm` : 'unavailable'}`,
  };
}

function buildSleepCard(ctx: CardContext): TrendCardModel {
  const vals = collectFinite(ctx.wellnessItems, (w) => w.sleep_duration_min);
  const sleepMin = ctx.sig?.sleep_duration_min ?? ctx.latest?.sleep_duration_min ?? null;
  const debt = ctx.sig?.sleep_debt_hours_7d ?? null;
  const score = ctx.latest?.sleep_score ?? null;
  return {
    id: 'sleep',
    label: 'Sleep Duration',
    glossaryTermId: 'sleep-debt',
    value: formatMinutesCompact(sleepMin),
    delta: debt !== null ? `${debt.toFixed(1)}h debt` : undefined,
    deltaTone: toneAbove(debt, 5, 2.5),
    deltaDirection: debt !== null && debt > 0 ? 'down' : 'flat',
    baselineNote: score !== null ? `Score ${Math.round(score)}/100` : '7d sleep balance',
    values: vals,
    baseline: 450,
    color: 'var(--series-tsb)',
    ariaLabel: `Sleep duration trend, latest ${formatMinutesCompact(sleepMin)}`,
  };
}

function buildBodyBatteryCard(ctx: CardContext): TrendCardModel {
  const vals = collectFinite(ctx.wellnessItems, (w) => w.body_battery_morning);
  const bb = ctx.sig?.body_battery_morning ?? ctx.latest?.body_battery_morning ?? null;
  const charged = ctx.latest?.body_battery_charged ?? null;
  return {
    id: 'body_battery',
    label: 'Body Battery',
    glossaryTermId: 'body-battery',
    value: bb !== null ? String(Math.round(bb)) : '—',
    unit: '/ 100',
    delta: charged !== null ? `+${Math.round(charged)} chg` : undefined,
    deltaTone: toneBelow(bb, 44, 64),
    deltaDirection: charged !== null && charged > 0 ? 'up' : 'flat',
    baselineNote: 'Morning recharge',
    values: vals,
    baseline: 75,
    color: 'var(--signal-ready)',
    ariaLabel: `Morning Body Battery trend, latest ${bb !== null ? Math.round(bb) : 'unavailable'}`,
  };
}

function buildStressCard(ctx: CardContext): TrendCardModel {
  const vals = collectFinite(ctx.wellnessItems, (w) => w.stress_avg);
  const stress = ctx.sig?.stress_avg ?? ctx.latest?.stress_avg ?? null;
  return {
    id: 'stress',
    label: 'Daily Stress',
    glossaryTermId: 'daily-stress',
    value: stress !== null ? String(Math.round(stress)) : '—',
    unit: 'avg',
    delta: stress !== null ? (stress >= 36 ? 'Elevated' : 'Calm') : undefined,
    deltaTone: toneAbove(stress, 50, 36),
    deltaDirection: stress !== null && stress >= 36 ? 'up' : 'flat',
    baselineNote: '24h autonomic load',
    values: vals,
    baseline: 30,
    color: 'var(--signal-caution)',
    ariaLabel: `Daily stress average trend, latest ${stress !== null ? Math.round(stress) : 'unavailable'}`,
  };
}

function spo2Tone(spo2: number | null): UiDeltaTone {
  if (spo2 === null) return 'neutral';
  if (spo2 < 94) return 'rest';
  return spo2 < 96 ? 'caution' : 'ready';
}

function buildSpo2Card(ctx: CardContext): TrendCardModel {
  const vals = collectFinite(ctx.wellnessItems, (w) => w.spo2_avg_pct);
  const spo2 = ctx.latest?.spo2_avg_pct ?? null;
  const vo2 = ctx.latest?.vo2_max_running ?? null;
  const isLow = spo2 !== null && spo2 < 96;
  return {
    id: 'spo2',
    label: 'SpO2 Saturation',
    glossaryTermId: 'spo2',
    value: spo2 !== null ? spo2.toFixed(1) : '—',
    unit: '%',
    delta: spo2 === null ? undefined : isLow ? 'Low' : 'Normal',
    deltaTone: spo2Tone(spo2),
    deltaDirection: isLow ? 'down' : 'flat',
    baselineNote: vo2 !== null ? `VO2 Max ${vo2.toFixed(1)}` : 'Overnight pulse ox',
    values: vals,
    baseline: 97,
    color: 'var(--series-swim)',
    ariaLabel: `SpO2 trend, latest ${spo2 !== null ? `${spo2.toFixed(1)}%` : 'unavailable'}`,
  };
}

const CARD_BUILDERS: readonly {
  readonly key: keyof VisiblePhysiologyFlags;
  readonly build: (ctx: CardContext) => TrendCardModel;
}[] = [
  { key: 'hrv', build: buildHrvCard },
  { key: 'resting_hr', build: buildRhrCard },
  { key: 'sleep', build: buildSleepCard },
  { key: 'body_battery', build: buildBodyBatteryCard },
  { key: 'stress', build: buildStressCard },
  { key: 'spo2', build: buildSpo2Card },
];

/** Builds the ordered list of enabled physiology KPI sparkline cards. */
export function buildPhysiologyCards(input: BuildPhysiologyCardsInput): readonly TrendCardModel[] {
  const ctx: CardContext = {
    sig: input.overview?.signals,
    latest: input.wellnessItems[input.wellnessItems.length - 1] ?? null,
    trendPoints: input.trendPoints,
    wellnessItems: input.wellnessItems,
  };
  return CARD_BUILDERS.filter(({ key }) => input.visibleMetrics?.[key] ?? true).map(({ build }) =>
    build(ctx),
  );
}
