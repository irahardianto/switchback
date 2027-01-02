import type { MetricToggles } from '@/features/auth';
import type { GlossaryTermId } from '@/features/glossary';
import type {
  DailyWellnessItem,
  ReadinessOverview,
  ReadinessTrendPoint,
  UiDeltaDirection,
  UiDeltaTone,
} from '@/features/readiness';
import { formatDelta, formatMinutesCompact, formatWeight } from '@/lib/format';
import type { UnitSystem } from '@/lib/format';

/** Normalized view model for a single telemetry KPI card with sparkline data. */
export interface TelemetryCardItem {
  readonly id: string;
  readonly label: string;
  readonly glossaryTermId?: GlossaryTermId | undefined;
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

/** Inputs required to build visible dashboard telemetry cards. */
export interface TelemetryCardsInput {
  readonly readiness: ReadinessOverview | null;
  readonly trendPoints: readonly ReadinessTrendPoint[];
  readonly wellnessItems: readonly DailyWellnessItem[];
  readonly metricToggles: MetricToggles | null | undefined;
  readonly units: UnitSystem;
}

function isFiniteNumber(value: number | null | undefined): value is number {
  return typeof value === 'number' && Number.isFinite(value);
}

function seriesOf<T>(items: readonly T[], pick: (item: T) => number | null | undefined): number[] {
  return items.map(pick).filter(isFiniteNumber).slice(-14);
}

function directionFromDelta(delta: number | null): UiDeltaDirection {
  if (delta === null || delta === 0) return 'flat';
  return delta > 0 ? 'up' : 'down';
}

function toneForLowBad(val: number | null, restMax: number, cautionMax: number): UiDeltaTone {
  if (val === null) return 'neutral';
  if (val <= restMax) return 'rest';
  return val <= cautionMax ? 'caution' : 'ready';
}

function toneForHighBad(val: number | null, restMin: number, cautionMin: number): UiDeltaTone {
  if (val === null) return 'neutral';
  if (val >= restMin) return 'rest';
  return val >= cautionMin ? 'caution' : 'ready';
}

function formatFixedOrDash(val: number | null, digits: number): string {
  return val === null ? '—' : val.toFixed(digits);
}

function formatRoundedOrDash(val: number | null): string {
  return val === null ? '—' : String(Math.round(val));
}

function isMetricVisible(
  toggles: MetricToggles | null | undefined,
  key: keyof MetricToggles,
  defaultVisible = true,
): boolean {
  return toggles ? toggles[key] : defaultVisible;
}

function buildHrvCard(
  ctx: TelemetryCardsInput,
  latest: DailyWellnessItem | null,
): TelemetryCardItem {
  const sig = ctx.readiness?.signals;
  const val = sig?.hrv_ms ?? latest?.hrv_overnight_ms ?? null;
  const delta = sig?.hrv_delta_pct ?? null;
  const base30 = sig?.hrv_baseline_30d_ms ?? undefined;
  return {
    id: 'hrv',
    label: 'HRV (7d vs 30d)',
    glossaryTermId: 'hrv',
    value: formatFixedOrDash(val, 1),
    unit: 'ms',
    delta: delta !== null ? formatDelta(delta, 1, '%') : undefined,
    deltaTone: toneForLowBad(delta, -15, -8),
    deltaDirection: directionFromDelta(delta),
    baselineNote: base30 !== undefined ? `30d ${base30.toFixed(1)} ms` : undefined,
    values: seriesOf(ctx.trendPoints, (p) => p.hrv_ms),
    baseline: base30,
    color: 'var(--series-hrv)',
    ariaLabel: `HRV 14-day sparkline, current ${val !== null ? `${val.toFixed(1)} ms` : 'unavailable'}`,
  };
}

function buildRestingHrCard(
  ctx: TelemetryCardsInput,
  latest: DailyWellnessItem | null,
): TelemetryCardItem {
  const sig = ctx.readiness?.signals;
  const val = sig?.resting_hr_bpm ?? latest?.resting_hr_bpm ?? null;
  const delta = sig?.resting_hr_delta_bpm ?? null;
  const base30 = sig?.resting_hr_baseline_30d ?? undefined;
  return {
    id: 'resting_hr',
    label: 'Resting HR',
    glossaryTermId: 'rhr',
    value: formatRoundedOrDash(val),
    unit: 'bpm',
    delta: delta !== null ? formatDelta(delta, 1, ' bpm') : undefined,
    deltaTone: toneForHighBad(delta, 5, 3),
    deltaDirection: directionFromDelta(delta),
    baselineNote: base30 !== undefined ? `30d ${base30.toFixed(1)} bpm` : undefined,
    values: seriesOf(ctx.trendPoints, (p) => p.resting_hr_bpm),
    baseline: base30,
    color: 'var(--series-rhr)',
    ariaLabel: `Resting HR 14-day sparkline, current ${val !== null ? `${Math.round(val)} bpm` : 'unavailable'}`,
  };
}

function buildSleepCard(
  ctx: TelemetryCardsInput,
  latest: DailyWellnessItem | null,
): TelemetryCardItem {
  const sig = ctx.readiness?.signals;
  const sleepMin = sig?.sleep_duration_min ?? latest?.sleep_duration_min ?? null;
  const debt = sig?.sleep_debt_hours_7d ?? null;
  const score = latest?.sleep_score;
  return {
    id: 'sleep',
    label: 'Sleep Debt',
    glossaryTermId: 'sleep-debt',
    value: debt !== null ? `${debt.toFixed(1)}h` : formatMinutesCompact(sleepMin),
    unit: debt !== null ? '7d debt' : undefined,
    delta: sleepMin !== null ? formatMinutesCompact(sleepMin) : undefined,
    deltaTone: toneForHighBad(debt, 5, 2.5),
    deltaDirection: debt !== null && debt > 0 ? 'down' : 'flat',
    baselineNote: isFiniteNumber(score) ? `Score ${Math.round(score)}` : 'Last night',
    values: seriesOf(ctx.wellnessItems, (w) => w.sleep_duration_min),
    baseline: 450,
    color: 'var(--series-tsb)',
    ariaLabel: `Sleep duration 14-day sparkline, latest ${formatMinutesCompact(sleepMin)}`,
  };
}

function resolveAcwrStatus(val: number | null): { tone: UiDeltaTone; label?: string } {
  if (val === null) return { tone: 'neutral' };
  if (val > 1.5) return { tone: 'rest', label: 'High Risk' };
  if (val > 1.3) return { tone: 'caution', label: 'Caution' };
  if (val < 0.8) return { tone: 'caution', label: 'Underload' };
  return { tone: 'ready', label: 'Sweet Spot' };
}

function buildAcwrCard(ctx: TelemetryCardsInput): TelemetryCardItem {
  const val = ctx.readiness?.training_load.acwr ?? null;
  const status = resolveAcwrStatus(val);
  return {
    id: 'acwr',
    label: 'ACWR Load Ratio',
    glossaryTermId: 'acwr',
    value: formatFixedOrDash(val, 2),
    delta: status.label,
    deltaTone: status.tone,
    deltaDirection: val !== null && val > 1.3 ? 'up' : 'flat',
    baselineNote: 'Target 0.80–1.30',
    values: seriesOf(ctx.trendPoints, (p) => p.acwr),
    baseline: 1.3,
    color: status.tone === 'caution' ? 'var(--signal-caution)' : 'var(--brand-primary)',
    ariaLabel: `ACWR 14-day sparkline, current ${val !== null ? val.toFixed(2) : 'unavailable'}`,
  };
}

function buildBodyBatteryCard(
  ctx: TelemetryCardsInput,
  latest: DailyWellnessItem | null,
): TelemetryCardItem {
  const val = ctx.readiness?.signals.body_battery_morning ?? latest?.body_battery_morning ?? null;
  const charged = latest?.body_battery_charged;
  return {
    id: 'body_battery',
    label: 'Body Battery',
    glossaryTermId: 'body-battery',
    value: formatRoundedOrDash(val),
    unit: '/ 100',
    delta: isFiniteNumber(charged) ? `+${Math.round(charged)}` : undefined,
    deltaTone: toneForLowBad(val, 44, 64),
    deltaDirection: 'up',
    baselineNote: 'Morning peak',
    values: seriesOf(ctx.wellnessItems, (w) => w.body_battery_morning),
    baseline: 75,
    color: 'var(--signal-ready)',
    ariaLabel: `Body Battery sparkline, morning ${val !== null ? Math.round(val) : 'unavailable'}`,
  };
}

function buildStressCard(
  ctx: TelemetryCardsInput,
  latest: DailyWellnessItem | null,
): TelemetryCardItem {
  const val = ctx.readiness?.signals.stress_avg ?? latest?.stress_avg ?? null;
  const elevated = val !== null && val >= 36;
  return {
    id: 'stress',
    label: 'Daily Stress',
    glossaryTermId: 'daily-stress',
    value: formatRoundedOrDash(val),
    unit: 'avg',
    delta: val !== null ? (elevated ? 'Elevated' : 'Calm') : undefined,
    deltaTone: toneForHighBad(val, 50, 36),
    deltaDirection: elevated ? 'up' : 'flat',
    baselineNote: '24h average',
    values: seriesOf(ctx.wellnessItems, (w) => w.stress_avg),
    baseline: 30,
    color: 'var(--signal-caution)',
    ariaLabel: `Stress 14-day sparkline, latest ${val !== null ? Math.round(val) : 'unavailable'}`,
  };
}

function buildSpo2Card(
  ctx: TelemetryCardsInput,
  latest: DailyWellnessItem | null,
): TelemetryCardItem {
  const val = latest?.spo2_avg_pct ?? null;
  const isNormal = val !== null && val >= 96;
  return {
    id: 'spo2',
    label: 'SpO2',
    glossaryTermId: 'spo2',
    value: formatFixedOrDash(val, 1),
    unit: '%',
    delta: val !== null ? (isNormal ? 'Normal' : 'Low') : undefined,
    deltaTone: toneForLowBad(val, 93.999, 95.999),
    deltaDirection: val !== null && !isNormal ? 'down' : 'flat',
    baselineNote: 'Overnight avg',
    values: seriesOf(ctx.wellnessItems, (w) => w.spo2_avg_pct),
    baseline: 97,
    color: 'var(--series-swim)',
    ariaLabel: `SpO2 sparkline, latest ${val !== null ? `${val.toFixed(1)}%` : 'unavailable'}`,
  };
}

function buildVo2MaxCard(
  ctx: TelemetryCardsInput,
  latest: DailyWellnessItem | null,
): TelemetryCardItem {
  const val = latest?.vo2_max_running ?? null;
  const fitnessAge = latest?.fitness_age;
  return {
    id: 'vo2_max',
    label: 'VO2 Max (Run)',
    glossaryTermId: 'vo2-max',
    value: formatFixedOrDash(val, 1),
    unit: 'mL/kg',
    delta: val !== null ? 'Trained' : undefined,
    deltaTone: 'ready',
    deltaDirection: 'up',
    baselineNote: isFiniteNumber(fitnessAge) ? `Fitness age ${fitnessAge}` : undefined,
    values: seriesOf(ctx.wellnessItems, (w) => w.vo2_max_running),
    color: 'var(--series-run)',
    ariaLabel: `VO2 Max sparkline, latest ${val !== null ? val.toFixed(1) : 'unavailable'}`,
  };
}

function buildOptionalWellnessCards(
  ctx: TelemetryCardsInput,
  latest: DailyWellnessItem | null,
): TelemetryCardItem[] {
  const cards: TelemetryCardItem[] = [];
  if (isMetricVisible(ctx.metricToggles, 'weight', false)) {
    const formatted = formatWeight(latest?.weight_kg, ctx.units);
    const [num, unit] = formatted.split(' ');
    cards.push({
      id: 'weight',
      label: 'Weight',
      value: num ?? '—',
      unit,
      deltaTone: 'neutral',
      deltaDirection: 'flat',
      baselineNote: 'Latest weigh-in',
      values: seriesOf(ctx.wellnessItems, (w) => w.weight_kg),
      color: 'var(--series-other)',
      ariaLabel: `Weight sparkline, latest ${formatted}`,
    });
  }
  if (isMetricVisible(ctx.metricToggles, 'steps', false)) {
    const val = latest?.steps ?? null;
    cards.push({
      id: 'steps',
      label: 'Daily Steps',
      value: val !== null ? val.toLocaleString('en-US') : '—',
      deltaTone: 'neutral',
      deltaDirection: 'flat',
      baselineNote: 'Daily movement',
      values: seriesOf(ctx.wellnessItems, (w) => w.steps),
      color: 'var(--series-other)',
      ariaLabel: `Daily steps sparkline, latest ${val ?? 'unavailable'}`,
    });
  }
  if (isMetricVisible(ctx.metricToggles, 'hydration', false)) {
    const val = latest?.hydration_ml ?? null;
    cards.push({
      id: 'hydration',
      label: 'Hydration',
      value: formatRoundedOrDash(val),
      unit: 'mL',
      deltaTone: 'neutral',
      deltaDirection: 'flat',
      baselineNote: 'Logged intake',
      values: seriesOf(ctx.wellnessItems, (w) => w.hydration_ml),
      color: 'var(--series-swim)',
      ariaLabel: `Hydration sparkline, latest ${val !== null ? `${Math.round(val)} mL` : 'unavailable'}`,
    });
  }
  return cards;
}

interface CardToggleEntry {
  readonly key: keyof MetricToggles;
  readonly build: (ctx: TelemetryCardsInput, latest: DailyWellnessItem | null) => TelemetryCardItem;
}

const PRIMARY_OPTIONAL_CARDS: readonly CardToggleEntry[] = [
  { key: 'body_battery', build: buildBodyBatteryCard },
  { key: 'stress', build: buildStressCard },
  { key: 'spo2', build: buildSpo2Card },
  { key: 'vo2_max', build: buildVo2MaxCard },
];

const CORE_PRE_ACWR_CARDS: readonly CardToggleEntry[] = [
  { key: 'hrv', build: buildHrvCard },
  { key: 'resting_hr', build: buildRestingHrCard },
  { key: 'sleep', build: buildSleepCard },
];

/** Builds the ordered list of visible telemetry KPI cards honoring user metric toggles. */
export function buildTelemetryCards(ctx: TelemetryCardsInput): TelemetryCardItem[] {
  const latest = ctx.wellnessItems.at(-1) ?? null;
  const cards: TelemetryCardItem[] = [];

  for (const entry of CORE_PRE_ACWR_CARDS) {
    if (isMetricVisible(ctx.metricToggles, entry.key)) {
      cards.push(entry.build(ctx, latest));
    }
  }
  // ACWR is always visible as a core training safety signal.
  cards.push(buildAcwrCard(ctx));
  for (const entry of PRIMARY_OPTIONAL_CARDS) {
    if (isMetricVisible(ctx.metricToggles, entry.key)) {
      cards.push(entry.build(ctx, latest));
    }
  }
  cards.push(...buildOptionalWellnessCards(ctx, latest));
  return cards;
}
