<script setup lang="ts">
import { computed } from 'vue';
import type { MetricToggles } from '@/features/auth';
import type {
  DailyWellnessItem,
  ReadinessOverview,
  ReadinessTrendPoint,
  UiDeltaDirection,
  UiDeltaTone,
} from '@/features/readiness';
import { BaseCard, MetricValue, SparklineSvg } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import type { GlossaryTermId } from '@/features/glossary';
import { formatDelta, formatMinutesCompact, formatWeight } from '@/lib/format';
import type { UnitSystem } from '@/lib/format';

interface Props {
  readiness: ReadinessOverview | null;
  trendPoints: readonly ReadinessTrendPoint[];
  wellnessItems: readonly DailyWellnessItem[];
  metricToggles?: MetricToggles | null | undefined;
  units?: UnitSystem | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  metricToggles: null,
  units: 'metric',
});

interface TelemetryCardItem {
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

function isMetricVisible(key: keyof MetricToggles, defaultVisible = true): boolean {
  if (!props.metricToggles) return defaultVisible;
  return props.metricToggles[key];
}

const latestWellness = computed<DailyWellnessItem | null>(() => {
  if (props.wellnessItems.length === 0) return null;
  return props.wellnessItems[props.wellnessItems.length - 1] ?? null;
});

const visibleCards = computed<readonly TelemetryCardItem[]>(() => {
  const sig = props.readiness?.signals;
  const load = props.readiness?.training_load;
  const latest = latestWellness.value;
  const cards: TelemetryCardItem[] = [];

  if (isMetricVisible('hrv')) {
    const hrvVals = props.trendPoints
      .map((p) => p.hrv_ms)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const hrvVal = sig?.hrv_ms ?? latest?.hrv_overnight_ms ?? null;
    const hrvDelta = sig?.hrv_delta_pct ?? null;
    cards.push({
      id: 'hrv',
      label: 'HRV (7d vs 30d)',
      glossaryTermId: 'hrv',
      value: hrvVal !== null ? hrvVal.toFixed(1) : '—',
      unit: 'ms',
      delta: hrvDelta !== null ? formatDelta(hrvDelta, 1, '%') : undefined,
      deltaTone:
        hrvDelta === null
          ? 'neutral'
          : hrvDelta <= -15
            ? 'rest'
            : hrvDelta <= -8
              ? 'caution'
              : 'ready',
      deltaDirection:
        hrvDelta === null ? 'flat' : hrvDelta > 0 ? 'up' : hrvDelta < 0 ? 'down' : 'flat',
      baselineNote:
        sig?.hrv_baseline_30d_ms !== null && sig?.hrv_baseline_30d_ms !== undefined
          ? `30d ${sig.hrv_baseline_30d_ms.toFixed(1)} ms`
          : undefined,
      values: hrvVals.slice(-14),
      baseline: sig?.hrv_baseline_30d_ms ?? undefined,
      color: 'var(--series-hrv)',
      ariaLabel: `HRV 14-day sparkline, current ${hrvVal !== null ? `${hrvVal.toFixed(1)} ms` : 'unavailable'}`,
    });
  }

  if (isMetricVisible('resting_hr')) {
    const rhrVals = props.trendPoints
      .map((p) => p.resting_hr_bpm)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const rhrVal = sig?.resting_hr_bpm ?? latest?.resting_hr_bpm ?? null;
    const rhrDelta = sig?.resting_hr_delta_bpm ?? null;
    cards.push({
      id: 'resting_hr',
      label: 'Resting HR',
      glossaryTermId: 'rhr',
      value: rhrVal !== null ? String(Math.round(rhrVal)) : '—',
      unit: 'bpm',
      delta: rhrDelta !== null ? formatDelta(rhrDelta, 1, ' bpm') : undefined,
      deltaTone:
        rhrDelta === null
          ? 'neutral'
          : rhrDelta >= 5
            ? 'rest'
            : rhrDelta >= 3
              ? 'caution'
              : 'ready',
      deltaDirection:
        rhrDelta === null ? 'flat' : rhrDelta > 0 ? 'up' : rhrDelta < 0 ? 'down' : 'flat',
      baselineNote:
        sig?.resting_hr_baseline_30d !== null && sig?.resting_hr_baseline_30d !== undefined
          ? `30d ${sig.resting_hr_baseline_30d.toFixed(1)} bpm`
          : undefined,
      values: rhrVals.slice(-14),
      baseline: sig?.resting_hr_baseline_30d ?? undefined,
      color: 'var(--series-rhr)',
      ariaLabel: `Resting HR 14-day sparkline, current ${rhrVal !== null ? `${Math.round(rhrVal)} bpm` : 'unavailable'}`,
    });
  }

  if (isMetricVisible('sleep')) {
    const sleepVals = props.wellnessItems
      .map((w) => w.sleep_duration_min)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const sleepMin = sig?.sleep_duration_min ?? latest?.sleep_duration_min ?? null;
    const debt = sig?.sleep_debt_hours_7d ?? null;
    cards.push({
      id: 'sleep',
      label: 'Sleep Debt',
      glossaryTermId: 'sleep-debt',
      value: debt !== null ? `${debt.toFixed(1)}h` : formatMinutesCompact(sleepMin),
      unit: debt !== null ? '7d debt' : undefined,
      delta: sleepMin !== null ? formatMinutesCompact(sleepMin) : undefined,
      deltaTone: debt === null ? 'neutral' : debt >= 5 ? 'rest' : debt >= 2.5 ? 'caution' : 'ready',
      deltaDirection: debt !== null && debt > 0 ? 'down' : 'flat',
      baselineNote:
        latest?.sleep_score !== null && latest?.sleep_score !== undefined
          ? `Score ${Math.round(latest.sleep_score)}`
          : 'Last night',
      values: sleepVals.slice(-14),
      baseline: 450,
      color: 'var(--series-tsb)',
      ariaLabel: `Sleep duration 14-day sparkline, latest ${formatMinutesCompact(sleepMin)}`,
    });
  }

  // ACWR is always visible as a core training safety signal.
  const acwrVals = props.trendPoints
    .map((p) => p.acwr)
    .filter((v): v is number => v !== null && Number.isFinite(v));
  const acwrVal = load?.acwr ?? null;
  const acwrTone: UiDeltaTone =
    acwrVal === null
      ? 'neutral'
      : acwrVal > 1.5
        ? 'rest'
        : acwrVal > 1.3 || acwrVal < 0.8
          ? 'caution'
          : 'ready';
  const acwrBandLabel =
    acwrVal === null
      ? undefined
      : acwrVal > 1.5
        ? 'High Risk'
        : acwrVal > 1.3
          ? 'Caution'
          : acwrVal < 0.8
            ? 'Underload'
            : 'Sweet Spot';
  cards.push({
    id: 'acwr',
    label: 'ACWR Load Ratio',
    glossaryTermId: 'acwr',
    value: acwrVal !== null ? acwrVal.toFixed(2) : '—',
    delta: acwrBandLabel,
    deltaTone: acwrTone,
    deltaDirection: acwrVal !== null && acwrVal > 1.3 ? 'up' : 'flat',
    baselineNote: 'Target 0.80–1.30',
    values: acwrVals.slice(-14),
    baseline: 1.3,
    color: acwrTone === 'caution' ? 'var(--signal-caution)' : 'var(--brand-primary)',
    ariaLabel: `ACWR 14-day sparkline, current ${acwrVal !== null ? acwrVal.toFixed(2) : 'unavailable'}`,
  });

  if (isMetricVisible('body_battery')) {
    const bbVals = props.wellnessItems
      .map((w) => w.body_battery_morning)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const bbVal = sig?.body_battery_morning ?? latest?.body_battery_morning ?? null;
    cards.push({
      id: 'body_battery',
      label: 'Body Battery',
      glossaryTermId: 'body-battery',
      value: bbVal !== null ? String(Math.round(bbVal)) : '—',
      unit: '/ 100',
      delta:
        latest?.body_battery_charged !== null && latest?.body_battery_charged !== undefined
          ? `+${Math.round(latest.body_battery_charged)}`
          : undefined,
      deltaTone:
        bbVal === null ? 'neutral' : bbVal < 45 ? 'rest' : bbVal < 65 ? 'caution' : 'ready',
      deltaDirection: 'up',
      baselineNote: 'Morning peak',
      values: bbVals.slice(-14),
      baseline: 75,
      color: 'var(--signal-ready)',
      ariaLabel: `Body Battery sparkline, morning ${bbVal !== null ? Math.round(bbVal) : 'unavailable'}`,
    });
  }

  if (isMetricVisible('stress')) {
    const stressVals = props.wellnessItems
      .map((w) => w.stress_avg)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const stressVal = sig?.stress_avg ?? latest?.stress_avg ?? null;
    cards.push({
      id: 'stress',
      label: 'Daily Stress',
      glossaryTermId: 'daily-stress',
      value: stressVal !== null ? String(Math.round(stressVal)) : '—',
      unit: 'avg',
      delta: stressVal !== null ? (stressVal >= 36 ? 'Elevated' : 'Calm') : undefined,
      deltaTone:
        stressVal === null
          ? 'neutral'
          : stressVal >= 50
            ? 'rest'
            : stressVal >= 36
              ? 'caution'
              : 'ready',
      deltaDirection: stressVal !== null && stressVal >= 36 ? 'up' : 'flat',
      baselineNote: '24h average',
      values: stressVals.slice(-14),
      baseline: 30,
      color: 'var(--signal-caution)',
      ariaLabel: `Stress 14-day sparkline, latest ${stressVal !== null ? Math.round(stressVal) : 'unavailable'}`,
    });
  }

  if (isMetricVisible('spo2')) {
    const spo2Vals = props.wellnessItems
      .map((w) => w.spo2_avg_pct)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const spo2Val = latest?.spo2_avg_pct ?? null;
    cards.push({
      id: 'spo2',
      label: 'SpO2',
      glossaryTermId: 'spo2',
      value: spo2Val !== null ? spo2Val.toFixed(1) : '—',
      unit: '%',
      delta: spo2Val !== null ? (spo2Val >= 96 ? 'Normal' : 'Low') : undefined,
      deltaTone:
        spo2Val === null ? 'neutral' : spo2Val < 94 ? 'rest' : spo2Val < 96 ? 'caution' : 'ready',
      deltaDirection: spo2Val !== null && spo2Val < 96 ? 'down' : 'flat',
      baselineNote: 'Overnight avg',
      values: spo2Vals.slice(-14),
      baseline: 97,
      color: 'var(--series-swim)',
      ariaLabel: `SpO2 sparkline, latest ${spo2Val !== null ? `${spo2Val.toFixed(1)}%` : 'unavailable'}`,
    });
  }

  if (isMetricVisible('vo2_max')) {
    const vo2Vals = props.wellnessItems
      .map((w) => w.vo2_max_running)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const vo2Val = latest?.vo2_max_running ?? null;
    cards.push({
      id: 'vo2_max',
      label: 'VO2 Max (Run)',
      glossaryTermId: 'vo2-max',
      value: vo2Val !== null ? vo2Val.toFixed(1) : '—',
      unit: 'mL/kg',
      delta: vo2Val !== null ? 'Trained' : undefined,
      deltaTone: 'ready',
      deltaDirection: 'up',
      baselineNote:
        latest?.fitness_age !== null && latest?.fitness_age !== undefined
          ? `Fitness age ${latest.fitness_age}`
          : undefined,
      values: vo2Vals.slice(-14),
      color: 'var(--series-run)',
      ariaLabel: `VO2 Max sparkline, latest ${vo2Val !== null ? vo2Val.toFixed(1) : 'unavailable'}`,
    });
  }

  if (isMetricVisible('weight', false)) {
    const weightVals = props.wellnessItems
      .map((w) => w.weight_kg)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const formatted = formatWeight(latest?.weight_kg, props.units);
    const parts = formatted.split(' ');
    cards.push({
      id: 'weight',
      label: 'Weight',
      value: parts[0] ?? '—',
      unit: parts[1],
      deltaTone: 'neutral',
      deltaDirection: 'flat',
      baselineNote: 'Latest weigh-in',
      values: weightVals.slice(-14),
      color: 'var(--series-other)',
      ariaLabel: `Weight sparkline, latest ${formatted}`,
    });
  }

  if (isMetricVisible('steps', false)) {
    const stepVals = props.wellnessItems
      .map((w) => w.steps)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const stepsVal = latest?.steps ?? null;
    cards.push({
      id: 'steps',
      label: 'Daily Steps',
      value: stepsVal !== null ? stepsVal.toLocaleString('en-US') : '—',
      deltaTone: 'neutral',
      deltaDirection: 'flat',
      baselineNote: 'Daily movement',
      values: stepVals.slice(-14),
      color: 'var(--series-other)',
      ariaLabel: `Daily steps sparkline, latest ${stepsVal ?? 'unavailable'}`,
    });
  }

  if (isMetricVisible('hydration', false)) {
    const hydVals = props.wellnessItems
      .map((w) => w.hydration_ml)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const hydVal = latest?.hydration_ml ?? null;
    cards.push({
      id: 'hydration',
      label: 'Hydration',
      value: hydVal !== null ? String(Math.round(hydVal)) : '—',
      unit: 'mL',
      deltaTone: 'neutral',
      deltaDirection: 'flat',
      baselineNote: 'Logged intake',
      values: hydVals.slice(-14),
      color: 'var(--series-swim)',
      ariaLabel: `Hydration sparkline, latest ${hydVal !== null ? `${Math.round(hydVal)} mL` : 'unavailable'}`,
    });
  }

  return cards;
});
</script>

<template>
  <div class="sb-telemetry-wrap">
    <div class="sb-telemetry-grid">
      <BaseCard
        v-for="(card, idx) in visibleCards"
        :key="card.id"
        padding="sm"
        class="sb-telemetry-card"
        :style="{ '--stagger-i': Math.min(idx, 5) }"
      >
        <MetricValue
          :label="card.label"
          :value="card.value"
          :unit="card.unit"
          :delta="card.delta"
          :delta-tone="card.deltaTone"
          :delta-direction="card.deltaDirection"
          :baseline-note="card.baselineNote"
        >
          <template v-if="card.glossaryTermId" #label-info>
            <TermInfoPopover :term-id="card.glossaryTermId" />
          </template>
          <template #sparkline>
            <SparklineSvg
              :values="card.values"
              :baseline="card.baseline"
              :color="card.color"
              :width="72"
              :height="32"
              :aria-label="card.ariaLabel"
            />
          </template>
        </MetricValue>
      </BaseCard>
    </div>
  </div>
</template>

<style scoped>
.sb-telemetry-wrap {
  container-type: inline-size;
  container-name: telemetry;
  min-width: 0;
}

.sb-telemetry-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

@container telemetry (min-width: 520px) {
  .sb-telemetry-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@container telemetry (min-width: 960px) {
  .sb-telemetry-grid {
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-5);
  }
}

.sb-telemetry-card {
  animation: fade-rise var(--duration-moderate) var(--ease-out-expo) both;
  animation-delay: calc(var(--stagger-i, 0) * 45ms);
}
</style>
