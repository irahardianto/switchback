<script setup lang="ts">
import { computed } from 'vue';
import { BaseCard, MetricValue, SparklineSvg } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import type { GlossaryTermId } from '@/features/glossary';
import { formatDelta, formatMinutesCompact } from '@/lib/format';
import type {
  DailyWellnessItem,
  ReadinessOverview,
  ReadinessTrendPoint,
  UiDeltaDirection,
  UiDeltaTone,
} from '../types';

export interface VisiblePhysiologyFlags {
  readonly hrv?: boolean | undefined;
  readonly resting_hr?: boolean | undefined;
  readonly sleep?: boolean | undefined;
  readonly body_battery?: boolean | undefined;
  readonly stress?: boolean | undefined;
  readonly spo2?: boolean | undefined;
}

interface Props {
  overview: ReadinessOverview | null;
  trendPoints: readonly ReadinessTrendPoint[];
  wellnessItems: readonly DailyWellnessItem[];
  visibleMetrics?: VisiblePhysiologyFlags | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  visibleMetrics: undefined,
});

interface TrendCardModel {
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

function isEnabled(key: keyof VisiblePhysiologyFlags): boolean {
  if (!props.visibleMetrics) return true;
  return props.visibleMetrics[key] ?? true;
}

const latestWellness = computed<DailyWellnessItem | null>(() => {
  if (props.wellnessItems.length === 0) return null;
  return props.wellnessItems[props.wellnessItems.length - 1] ?? null;
});

const cards = computed<readonly TrendCardModel[]>(() => {
  const sig = props.overview?.signals;
  const latest = latestWellness.value;
  const items: TrendCardModel[] = [];

  if (isEnabled('hrv')) {
    const hrvVals = props.trendPoints
      .map((p) => p.hrv_ms)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const hrvVal = sig?.hrv_ms ?? latest?.hrv_overnight_ms ?? null;
    const hrvDelta = sig?.hrv_delta_pct ?? null;
    const hrvTone: UiDeltaTone =
      hrvDelta === null
        ? 'neutral'
        : hrvDelta <= -15
          ? 'rest'
          : hrvDelta <= -8
            ? 'caution'
            : 'ready';
    items.push({
      id: 'hrv',
      label: 'HRV (Overnight)',
      glossaryTermId: 'hrv',
      value: hrvVal !== null ? hrvVal.toFixed(1) : '—',
      unit: 'ms',
      delta: hrvDelta !== null ? formatDelta(hrvDelta, 1, '%') : undefined,
      deltaTone: hrvTone,
      deltaDirection:
        hrvDelta === null ? 'flat' : hrvDelta > 0 ? 'up' : hrvDelta < 0 ? 'down' : 'flat',
      baselineNote:
        sig?.hrv_baseline_30d_ms !== null && sig?.hrv_baseline_30d_ms !== undefined
          ? `vs 30d ${sig.hrv_baseline_30d_ms.toFixed(1)} ms`
          : undefined,
      values: hrvVals,
      baseline: sig?.hrv_baseline_30d_ms ?? undefined,
      color: 'var(--series-hrv)',
      ariaLabel: `HRV trend across ${hrvVals.length} days, latest ${hrvVal !== null ? `${hrvVal.toFixed(1)} ms` : 'unavailable'}`,
    });
  }

  if (isEnabled('resting_hr')) {
    const rhrVals = props.trendPoints
      .map((p) => p.resting_hr_bpm)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const rhrVal = sig?.resting_hr_bpm ?? latest?.resting_hr_bpm ?? null;
    const rhrDelta = sig?.resting_hr_delta_bpm ?? null;
    const rhrTone: UiDeltaTone =
      rhrDelta === null ? 'neutral' : rhrDelta >= 5 ? 'rest' : rhrDelta >= 3 ? 'caution' : 'ready';
    items.push({
      id: 'resting_hr',
      label: 'Resting HR',
      glossaryTermId: 'rhr',
      value: rhrVal !== null ? String(Math.round(rhrVal)) : '—',
      unit: 'bpm',
      delta: rhrDelta !== null ? formatDelta(rhrDelta, 1, ' bpm') : undefined,
      deltaTone: rhrTone,
      deltaDirection:
        rhrDelta === null ? 'flat' : rhrDelta > 0 ? 'up' : rhrDelta < 0 ? 'down' : 'flat',
      baselineNote:
        sig?.resting_hr_baseline_30d !== null && sig?.resting_hr_baseline_30d !== undefined
          ? `vs 30d ${sig.resting_hr_baseline_30d.toFixed(1)} bpm`
          : undefined,
      values: rhrVals,
      baseline: sig?.resting_hr_baseline_30d ?? undefined,
      color: 'var(--series-rhr)',
      ariaLabel: `Resting heart rate trend across ${rhrVals.length} days, latest ${rhrVal !== null ? `${Math.round(rhrVal)} bpm` : 'unavailable'}`,
    });
  }

  if (isEnabled('sleep')) {
    const sleepVals = props.wellnessItems
      .map((w) => w.sleep_duration_min)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const sleepMin = sig?.sleep_duration_min ?? latest?.sleep_duration_min ?? null;
    const debt = sig?.sleep_debt_hours_7d ?? null;
    const sleepTone: UiDeltaTone =
      debt === null ? 'neutral' : debt >= 5 ? 'rest' : debt >= 2.5 ? 'caution' : 'ready';
    items.push({
      id: 'sleep',
      label: 'Sleep Duration',
      glossaryTermId: 'sleep-debt',
      value: formatMinutesCompact(sleepMin),
      delta: debt !== null ? `${debt.toFixed(1)}h debt` : undefined,
      deltaTone: sleepTone,
      deltaDirection: debt !== null && debt > 0 ? 'down' : 'flat',
      baselineNote:
        latest?.sleep_score !== null && latest?.sleep_score !== undefined
          ? `Score ${Math.round(latest.sleep_score)}/100`
          : '7d sleep balance',
      values: sleepVals,
      baseline: 450,
      color: 'var(--series-tsb)',
      ariaLabel: `Sleep duration trend, latest ${formatMinutesCompact(sleepMin)}`,
    });
  }

  if (isEnabled('body_battery')) {
    const bbVals = props.wellnessItems
      .map((w) => w.body_battery_morning)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const bbVal = sig?.body_battery_morning ?? latest?.body_battery_morning ?? null;
    const charged = latest?.body_battery_charged ?? null;
    const bbTone: UiDeltaTone =
      bbVal === null ? 'neutral' : bbVal < 45 ? 'rest' : bbVal < 65 ? 'caution' : 'ready';
    items.push({
      id: 'body_battery',
      label: 'Body Battery',
      glossaryTermId: 'body-battery',
      value: bbVal !== null ? String(Math.round(bbVal)) : '—',
      unit: '/ 100',
      delta: charged !== null ? `+${Math.round(charged)} chg` : undefined,
      deltaTone: bbTone,
      deltaDirection: charged !== null && charged > 0 ? 'up' : 'flat',
      baselineNote: 'Morning recharge',
      values: bbVals,
      baseline: 75,
      color: 'var(--signal-ready)',
      ariaLabel: `Morning Body Battery trend, latest ${bbVal !== null ? Math.round(bbVal) : 'unavailable'}`,
    });
  }

  if (isEnabled('stress')) {
    const stressVals = props.wellnessItems
      .map((w) => w.stress_avg)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const stressVal = sig?.stress_avg ?? latest?.stress_avg ?? null;
    const stressTone: UiDeltaTone =
      stressVal === null
        ? 'neutral'
        : stressVal >= 50
          ? 'rest'
          : stressVal >= 36
            ? 'caution'
            : 'ready';
    items.push({
      id: 'stress',
      label: 'Daily Stress',
      glossaryTermId: 'daily-stress',
      value: stressVal !== null ? String(Math.round(stressVal)) : '—',
      unit: 'avg',
      delta: stressVal !== null ? (stressVal >= 36 ? 'Elevated' : 'Calm') : undefined,
      deltaTone: stressTone,
      deltaDirection: stressVal !== null && stressVal >= 36 ? 'up' : 'flat',
      baselineNote: '24h autonomic load',
      values: stressVals,
      baseline: 30,
      color: 'var(--signal-caution)',
      ariaLabel: `Daily stress average trend, latest ${stressVal !== null ? Math.round(stressVal) : 'unavailable'}`,
    });
  }

  if (isEnabled('spo2')) {
    const spo2Vals = props.wellnessItems
      .map((w) => w.spo2_avg_pct)
      .filter((v): v is number => v !== null && Number.isFinite(v));
    const spo2Val = latest?.spo2_avg_pct ?? null;
    const spo2Tone: UiDeltaTone =
      spo2Val === null ? 'neutral' : spo2Val < 94 ? 'rest' : spo2Val < 96 ? 'caution' : 'ready';
    items.push({
      id: 'spo2',
      label: 'SpO2 Saturation',
      glossaryTermId: 'spo2',
      value: spo2Val !== null ? spo2Val.toFixed(1) : '—',
      unit: '%',
      delta: spo2Val !== null ? (spo2Val >= 96 ? 'Normal' : 'Low') : undefined,
      deltaTone: spo2Tone,
      deltaDirection: spo2Val !== null && spo2Val < 96 ? 'down' : 'flat',
      baselineNote:
        latest?.vo2_max_running !== null && latest?.vo2_max_running !== undefined
          ? `VO2 Max ${latest.vo2_max_running.toFixed(1)}`
          : 'Overnight pulse ox',
      values: spo2Vals,
      baseline: 97,
      color: 'var(--series-swim)',
      ariaLabel: `SpO2 trend, latest ${spo2Val !== null ? `${spo2Val.toFixed(1)}%` : 'unavailable'}`,
    });
  }

  return items;
});
</script>

<template>
  <div class="sb-phys-grid">
    <BaseCard
      v-for="(card, idx) in cards"
      :key="card.id"
      padding="sm"
      class="sb-phys-card"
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
        <template #label-info>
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
</template>

<style scoped>
.sb-phys-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

@media (min-width: 640px) {
  .sb-phys-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (min-width: 1024px) {
  .sb-phys-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-5);
  }
}

.sb-phys-card {
  animation: fade-rise var(--duration-moderate) var(--ease-out-expo) both;
  animation-delay: calc(var(--stagger-i, 0) * 45ms);
}
</style>
