<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  CategoryScale,
  Chart as ChartJS,
  Filler,
  Legend,
  LinearScale,
  LineController,
  LineElement,
  PointElement,
  Tooltip,
} from 'chart.js';
import type { ChartData, ChartOptions } from 'chart.js';
import { Line } from 'vue-chartjs';
import { Table2 } from 'lucide-vue-next';
import { useTheme } from '@/composables/useTheme';
import { BaseButton, BaseCard } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import { formatShortDate } from '@/lib/format';
import { buildBaseTooltipAndScales, colorWithAlpha, readChartThemePalette } from '../chartTheme';
import type { ReadinessTrendPoint } from '../types';

interface Props {
  points: readonly ReadinessTrendPoint[];
  height?: number | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  height: 260,
});

ChartJS.register(
  CategoryScale,
  LinearScale,
  PointElement,
  LineElement,
  LineController,
  Filler,
  Tooltip,
  Legend,
);

const { isDark } = useTheme();
const activeMetric = ref<'hrv' | 'rhr'>('hrv');
const showTable = ref(false);

const palette = computed(() => readChartThemePalette(isDark.value));

interface ComputedSeriesPoint {
  readonly date: string;
  readonly value: number | null;
  readonly ma7: number | null;
  readonly bandLow: number | null;
  readonly bandHigh: number | null;
}

const seriesData = computed<readonly ComputedSeriesPoint[]>(() => {
  const rawValues = props.points.map((p) =>
    activeMetric.value === 'hrv' ? p.hrv_ms : p.resting_hr_bpm,
  );

  return props.points.map((point, idx) => {
    const window7 = rawValues
      .slice(Math.max(0, idx - 6), idx + 1)
      .filter((v): v is number => v !== null);
    const ma7 = window7.length > 0 ? window7.reduce((sum, v) => sum + v, 0) / window7.length : null;

    const window30 = rawValues
      .slice(Math.max(0, idx - 29), idx + 1)
      .filter((v): v is number => v !== null);

    let bandLow: number | null = null;
    let bandHigh: number | null = null;
    if (window30.length > 0) {
      const mean = window30.reduce((sum, v) => sum + v, 0) / window30.length;
      const variance = window30.reduce((sum, v) => sum + (v - mean) ** 2, 0) / window30.length;
      const sd = Math.max(activeMetric.value === 'hrv' ? 3.5 : 1.5, Math.sqrt(variance));
      bandLow = Math.round((mean - sd) * 10) / 10;
      bandHigh = Math.round((mean + sd) * 10) / 10;
    }

    return {
      date: point.date,
      value: rawValues[idx] ?? null,
      ma7: ma7 !== null ? Math.round(ma7 * 10) / 10 : null,
      bandLow,
      bandHigh,
    };
  });
});

const latestEntry = computed<ComputedSeriesPoint | null>(() => {
  if (seriesData.value.length === 0) return null;
  return seriesData.value[seriesData.value.length - 1] ?? null;
});

const chartAriaLabel = computed<string>(() => {
  const latest = latestEntry.value;
  const label = activeMetric.value === 'hrv' ? 'HRV' : 'Resting Heart Rate';
  if (!latest || latest.value === null) {
    return `${label} baseline band chart with no data loaded.`;
  }
  const unit = activeMetric.value === 'hrv' ? 'ms' : 'bpm';
  return `${label} rolling baseline chart over ${props.points.length} days: latest ${latest.value.toFixed(1)} ${unit}, 7-day average ${latest.ma7?.toFixed(1) ?? 'unavailable'} ${unit}.`;
});

type BaselinePalette = ReturnType<typeof readChartThemePalette>;

function resolveHrvPointColor(
  val: number,
  entry: ComputedSeriesPoint,
  rawPoint: ReadinessTrendPoint | undefined,
  pal: BaselinePalette,
): string {
  const ref30 = rawPoint?.hrv_baseline_30d_ms ?? entry.ma7;
  if (!ref30 || ref30 <= 0) {
    return pal.seriesHrv;
  }
  const pctDiff = ((val - ref30) / ref30) * 100;
  if (pctDiff <= -15) return pal.signalRest;
  if (pctDiff <= -8) return pal.signalCaution;
  return pal.seriesHrv;
}

function resolveRhrPointColor(
  val: number,
  entry: ComputedSeriesPoint,
  pal: BaselinePalette,
): string {
  const bandMid =
    entry.bandLow !== null && entry.bandHigh !== null
      ? (entry.bandLow + entry.bandHigh) / 2
      : entry.ma7;
  if (bandMid === null) {
    return pal.seriesRhr;
  }
  const delta = val - bandMid;
  if (delta >= 5) return pal.signalRest;
  if (delta >= 3) return pal.signalCaution;
  return pal.seriesRhr;
}

function resolveBaselinePointColor(
  isHrv: boolean,
  entry: ComputedSeriesPoint,
  rawPoint: ReadinessTrendPoint | undefined,
  pal: BaselinePalette,
): string {
  if (entry.value === null) {
    return isHrv ? pal.seriesHrv : pal.seriesRhr;
  }
  return isHrv
    ? resolveHrvPointColor(entry.value, entry, rawPoint, pal)
    : resolveRhrPointColor(entry.value, entry, pal);
}

const chartData = computed<ChartData<'line', (number | null)[], string>>(() => {
  const pal = palette.value;
  const isHrv = activeMetric.value === 'hrv';
  const baseColor = isHrv ? pal.seriesHrv : pal.seriesRhr;
  const washAlpha = isDark.value ? 0.14 : 0.1;
  const labels = seriesData.value.map((p) => formatShortDate(p.date));
  const pointColors = seriesData.value.map((entry, idx) =>
    resolveBaselinePointColor(isHrv, entry, props.points[idx], pal),
  );

  return {
    labels,
    datasets: [
      {
        label: '30d Band Upper',
        data: seriesData.value.map((p) => p.bandHigh),
        borderColor: 'transparent',
        backgroundColor: 'transparent',
        pointRadius: 0,
        pointHoverRadius: 0,
        fill: false,
        tension: 0.3,
      },
      {
        label: '30d Rolling Band',
        data: seriesData.value.map((p) => p.bandLow),
        borderColor: 'transparent',
        backgroundColor: colorWithAlpha(baseColor, washAlpha),
        pointRadius: 0,
        pointHoverRadius: 0,
        fill: '-1',
        tension: 0.3,
      },
      {
        label: '7d Moving Avg',
        data: seriesData.value.map((p) => p.ma7),
        borderColor: baseColor,
        backgroundColor: baseColor,
        borderWidth: 2,
        tension: 0.3,
        pointRadius: 0,
        pointHoverRadius: 4,
        fill: false,
      },
      {
        label: isHrv ? 'Nightly HRV (ms)' : 'Resting HR (bpm)',
        data: seriesData.value.map((p) => p.value),
        borderColor: 'transparent',
        backgroundColor: pointColors,
        pointBackgroundColor: pointColors,
        pointBorderColor: pal.bgSurface,
        pointBorderWidth: 1,
        pointRadius: 3,
        pointHoverRadius: 5,
        showLine: false,
      },
    ],
  };
});

const chartOptions = computed<ChartOptions<'line'>>(() => {
  const pal = palette.value;
  const base = buildBaseTooltipAndScales(pal);

  return {
    responsive: true,
    maintainAspectRatio: false,
    animation: {
      duration: pal.animationDurationMs,
      easing: 'easeOutQuart',
    },
    interaction: {
      mode: 'index',
      intersect: false,
    },
    plugins: {
      legend: { display: false },
      tooltip: {
        ...base.tooltip,
        filter: (item) => item.dataset.label !== '30d Band Upper',
      },
    },
    scales: {
      x: base.xScale,
      y: {
        grid: base.yGridStyle,
        border: { display: false },
        ticks: base.yTickStyle,
      },
    },
  };
});

const recentTableRows = computed(() => [...seriesData.value].slice(-10).reverse());
</script>

<template>
  <BaseCard class="sb-baseline-card">
    <template #header>
      <div class="sb-baseline-card__header">
        <div>
          <span class="sb-baseline-card__eyebrow">Autonomic Baselines</span>
          <h2 class="sb-baseline-card__title">
            <span>{{
              activeMetric === 'hrv' ? 'HRV Rolling Baseline' : 'Resting HR Baseline'
            }}</span>
            <TermInfoPopover :term-id="activeMetric === 'hrv' ? 'hrv' : 'rhr'" />
          </h2>
        </div>

        <div class="sb-baseline-card__controls">
          <div class="sb-seg-toggle" role="radiogroup" aria-label="Baseline metric">
            <button
              type="button"
              :class="[
                'sb-seg-toggle__btn',
                { 'sb-seg-toggle__btn--active': activeMetric === 'hrv' },
              ]"
              role="radio"
              :aria-checked="activeMetric === 'hrv'"
              @click="activeMetric = 'hrv'"
            >
              HRV
            </button>
            <button
              type="button"
              :class="[
                'sb-seg-toggle__btn',
                { 'sb-seg-toggle__btn--active': activeMetric === 'rhr' },
              ]"
              role="radio"
              :aria-checked="activeMetric === 'rhr'"
              @click="activeMetric = 'rhr'"
            >
              RHR
            </button>
          </div>

          <BaseButton
            variant="ghost"
            size="sm"
            :aria-expanded="showTable"
            @click="showTable = !showTable"
          >
            <template #leading>
              <Table2 :size="14" aria-hidden="true" />
            </template>
            {{ showTable ? 'Hide table' : 'Data table' }}
          </BaseButton>
        </div>
      </div>
    </template>

    <div class="sb-baseline-card__body">
      <div class="sb-baseline-legend">
        <span class="sb-baseline-legend__item">
          <span class="sb-baseline-legend__band" aria-hidden="true" />
          30d Baseline Band
        </span>
        <span class="sb-baseline-legend__item">
          <span
            :class="[
              'sb-baseline-legend__line',
              activeMetric === 'hrv'
                ? 'sb-baseline-legend__line--hrv'
                : 'sb-baseline-legend__line--rhr',
            ]"
            aria-hidden="true"
          />
          7d Moving Avg
        </span>
        <span class="sb-baseline-legend__item">
          <span
            class="sb-baseline-legend__dot sb-baseline-legend__dot--caution"
            aria-hidden="true"
          />
          Strain Flag
        </span>
      </div>

      <div
        class="sb-chart-canvas-wrap"
        :style="{ height: `${height}px` }"
        role="img"
        :aria-label="chartAriaLabel"
      >
        <Line :data="chartData" :options="chartOptions" />
      </div>

      <div v-if="showTable" class="sb-chart-table-wrap">
        <table class="sb-chart-table">
          <thead>
            <tr>
              <th scope="col">Date</th>
              <th scope="col" class="num">
                {{ activeMetric === 'hrv' ? 'HRV (ms)' : 'RHR (bpm)' }}
              </th>
              <th scope="col" class="num">7d Avg</th>
              <th scope="col" class="num">30d Band</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in recentTableRows" :key="row.date">
              <td class="font-telemetry">{{ row.date }}</td>
              <td class="font-telemetry num">
                {{ row.value !== null ? row.value.toFixed(1) : '—' }}
              </td>
              <td class="font-telemetry num">
                {{ row.ma7 !== null ? row.ma7.toFixed(1) : '—' }}
              </td>
              <td class="font-telemetry num">
                {{
                  row.bandLow !== null && row.bandHigh !== null
                    ? `${row.bandLow.toFixed(1)}–${row.bandHigh.toFixed(1)}`
                    : '—'
                }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-baseline-card__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-3);
}

.sb-baseline-card__eyebrow {
  display: block;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-baseline-card__title {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  margin-top: 2px;
}

.sb-baseline-card__controls {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-seg-toggle {
  display: inline-flex;
  padding: 2px;
  border-radius: var(--radius-sm);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-seg-toggle__btn {
  border: 0;
  background: transparent;
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: var(--text-caption);
  font-weight: 600;
  padding: 4px 10px;
  border-radius: var(--radius-xs);
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-seg-toggle__btn--active {
  background-color: var(--bg-surface);
  color: var(--brand-primary);
  box-shadow: var(--shadow-xs);
}

.sb-baseline-card__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-baseline-legend {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
  font-size: var(--text-caption);
  color: var(--text-secondary);
}

.sb-baseline-legend__item {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
}

.sb-baseline-legend__band {
  width: 12px;
  height: 10px;
  border-radius: 2px;
  background-color: var(--brand-soft);
  border: 1px solid var(--border-strong);
}

.sb-baseline-legend__line {
  width: 14px;
  height: 2px;
  border-radius: 1px;
}

.sb-baseline-legend__line--hrv {
  background-color: var(--series-hrv);
}

.sb-baseline-legend__line--rhr {
  background-color: var(--series-rhr);
}

.sb-baseline-legend__dot {
  width: 7px;
  height: 7px;
  border-radius: var(--radius-pill);
}

.sb-baseline-legend__dot--caution {
  background-color: var(--signal-caution);
}

.sb-chart-canvas-wrap {
  position: relative;
  width: 100%;
}

.sb-chart-table-wrap {
  overflow-x: auto;
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
}

.sb-chart-table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--text-mono-table);
}

.sb-chart-table th,
.sb-chart-table td {
  padding: var(--space-2) var(--space-3);
  border-bottom: 1px solid var(--border-hairline);
  text-align: left;
  color: var(--text-primary);
}

.sb-chart-table th {
  background-color: var(--bg-subtle);
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--text-secondary);
}

.sb-chart-table th.num,
.sb-chart-table td.num {
  text-align: right;
}

.sb-chart-table tbody tr:last-child td {
  border-bottom: 0;
}

@media (pointer: coarse) {
  .sb-seg-toggle__btn {
    min-height: var(--space-11);
    padding: 0 var(--space-3);
  }
}
</style>
