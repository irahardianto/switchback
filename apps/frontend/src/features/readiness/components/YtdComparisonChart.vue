<script setup lang="ts">
import { computed, ref, useId } from 'vue';
import {
  BarController,
  BarElement,
  CategoryScale,
  Chart as ChartJS,
  Legend,
  LinearScale,
  LineController,
  LineElement,
  PointElement,
  Tooltip,
} from 'chart.js';
import { Bar, Line } from 'vue-chartjs';
import { Table2 } from 'lucide-vue-next';
import { BaseButton, BaseCard } from '@/components/ui';
import { useTheme } from '@/composables/useTheme';
import type { UnitSystem } from '@/lib/format';
import { readChartThemePalette } from '../chartTheme';
import {
  buildAnnualVolumeChartData,
  buildBarChartOptions,
  buildBenchmarkChartData,
  buildBenchmarkChartOptions,
  buildBySportChartData,
  buildComparisonChartAriaLabel,
  buildComparisonChartTable,
  buildSportSeriesMeta,
  resolveMetricUnitLabel,
} from '../comparisonsCharts';
import type {
  BenchmarkMetric,
  ComparisonChartMode,
  ComparisonSport,
  TrainingComparisonsResponse,
  VolumeMetric,
} from '../comparisonsTypes';

interface Props {
  report: TrainingComparisonsResponse;
  units?: UnitSystem | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
});

ChartJS.register(
  CategoryScale,
  LinearScale,
  BarElement,
  BarController,
  LineElement,
  LineController,
  PointElement,
  Tooltip,
  Legend,
);

const { isDark } = useTheme();
const tableId = useId();
const chartMode = ref<ComparisonChartMode>('by_sport');
const volumeMetric = ref<VolumeMetric>('hours');
const benchmarkMetric = ref<BenchmarkMetric>('vdot');
const hiddenSports = ref<Set<ComparisonSport>>(new Set());
const showTable = ref(false);

const modeChoices: readonly { id: ComparisonChartMode; label: string }[] = [
  { id: 'by_sport', label: 'By Sport (YTD)' },
  { id: 'annual_volume', label: 'Annual Volume' },
  { id: 'benchmarks', label: 'Benchmarks' },
];

const volumeChoices: readonly { id: VolumeMetric; label: string }[] = [
  { id: 'hours', label: 'Hours' },
  { id: 'distance', label: 'Distance' },
  { id: 'tss', label: 'TSS' },
];

const benchmarkChoices: readonly { id: BenchmarkMetric; label: string }[] = [
  { id: 'vdot', label: 'VDOT' },
  { id: 'ftp', label: 'FTP' },
  { id: 'css', label: 'CSS' },
];

const palette = computed(() => readChartThemePalette(isDark.value));
const sportMetaList = computed(() => buildSportSeriesMeta(palette.value));

const unitLabel = computed(() =>
  resolveMetricUnitLabel(chartMode.value, volumeMetric.value, benchmarkMetric.value, props.units),
);

const barData = computed(() =>
  chartMode.value === 'by_sport'
    ? buildBySportChartData(
        props.report.ytd.series,
        volumeMetric.value,
        props.units,
        palette.value,
        hiddenSports.value,
      )
    : buildAnnualVolumeChartData(
        props.report.calendar_years,
        props.report.as_of_date,
        volumeMetric.value,
        props.units,
        palette.value,
      ),
);

const barOptions = computed(() => buildBarChartOptions(palette.value, unitLabel.value));

const lineData = computed(() =>
  buildBenchmarkChartData(props.report.calendar_years, benchmarkMetric.value, palette.value),
);

const lineOptions = computed(() =>
  buildBenchmarkChartOptions(palette.value, benchmarkMetric.value),
);

const chartAriaLabel = computed(() =>
  buildComparisonChartAriaLabel(
    chartMode.value,
    volumeMetric.value,
    benchmarkMetric.value,
    props.report,
  ),
);

const tableModel = computed(() =>
  buildComparisonChartTable(
    chartMode.value,
    volumeMetric.value,
    benchmarkMetric.value,
    props.report,
    props.units,
  ),
);

function toggleSport(sport: ComparisonSport): void {
  const next = new Set(hiddenSports.value);
  if (next.has(sport)) {
    next.delete(sport);
  } else {
    next.add(sport);
  }
  hiddenSports.value = next;
}
</script>

<template>
  <BaseCard class="sb-ytd-chart">
    <template #header>
      <div class="sb-ytd-chart__header">
        <div>
          <span class="sb-ytd-chart__eyebrow">Historical Rollups</span>
          <h2 class="sb-ytd-chart__title">Multi-Year Comparison</h2>
        </div>

        <div class="sb-ytd-chart__controls">
          <div class="sb-cmp-seg" role="radiogroup" aria-label="Comparison chart mode">
            <button
              v-for="mode in modeChoices"
              :key="mode.id"
              type="button"
              role="radio"
              :aria-checked="chartMode === mode.id"
              :class="['sb-cmp-seg__btn', { 'sb-cmp-seg__btn--active': chartMode === mode.id }]"
              @click="chartMode = mode.id"
            >
              {{ mode.label }}
            </button>
          </div>

          <BaseButton
            variant="ghost"
            size="sm"
            :aria-expanded="showTable"
            :aria-controls="tableId"
            @click="showTable = !showTable"
          >
            <template #leading>
              <Table2 :size="14" aria-hidden="true" />
            </template>
            {{ showTable ? 'Hide data table' : 'Show data table' }}
          </BaseButton>
        </div>
      </div>
    </template>

    <div class="sb-ytd-chart__body">
      <div class="sb-ytd-chart__subbar">
        <div
          v-if="chartMode !== 'benchmarks'"
          class="sb-cmp-seg"
          role="radiogroup"
          aria-label="Volume metric"
        >
          <button
            v-for="choice in volumeChoices"
            :key="choice.id"
            type="button"
            role="radio"
            :aria-checked="volumeMetric === choice.id"
            :class="[
              'sb-cmp-seg__btn',
              'font-telemetry',
              { 'sb-cmp-seg__btn--active': volumeMetric === choice.id },
            ]"
            @click="volumeMetric = choice.id"
          >
            {{ choice.label }}
          </button>
        </div>

        <div v-else class="sb-cmp-seg" role="radiogroup" aria-label="Benchmark metric">
          <button
            v-for="choice in benchmarkChoices"
            :key="choice.id"
            type="button"
            role="radio"
            :aria-checked="benchmarkMetric === choice.id"
            :class="[
              'sb-cmp-seg__btn',
              'font-telemetry',
              { 'sb-cmp-seg__btn--active': benchmarkMetric === choice.id },
            ]"
            @click="benchmarkMetric = choice.id"
          >
            {{ choice.label }}
          </button>
        </div>

        <div
          v-if="chartMode === 'by_sport'"
          class="sb-ytd-legend"
          aria-label="Toggle sport series visibility"
        >
          <button
            v-for="meta in sportMetaList"
            :key="meta.sport"
            type="button"
            :aria-pressed="!hiddenSports.has(meta.sport)"
            :class="[
              'sb-ytd-legend__pill',
              { 'sb-ytd-legend__pill--hidden': hiddenSports.has(meta.sport) },
            ]"
            @click="toggleSport(meta.sport)"
          >
            <span
              class="sb-ytd-legend__dot"
              :style="{ backgroundColor: meta.color }"
              aria-hidden="true"
            />
            <span>{{ meta.label }}</span>
          </button>
        </div>
      </div>

      <div class="sb-ytd-canvas" role="img" :aria-label="chartAriaLabel">
        <Bar v-if="chartMode !== 'benchmarks'" :data="barData" :options="barOptions" />
        <Line v-else :data="lineData" :options="lineOptions" />
      </div>

      <div v-if="showTable" :id="tableId" class="sb-ytd-table-wrap">
        <table class="sb-ytd-table">
          <thead>
            <tr>
              <th
                v-for="(header, idx) in tableModel.headers"
                :key="header"
                scope="col"
                :class="{ num: idx > 0 }"
              >
                {{ header }}
              </th>
            </tr>
          </thead>
          <tbody class="font-telemetry">
            <tr v-for="row in tableModel.rows" :key="row[0]">
              <td v-for="(cell, idx) in row" :key="`${row[0]}-${idx}`" :class="{ num: idx > 0 }">
                {{ cell }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-ytd-chart__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  width: 100%;
}

.sb-ytd-chart__eyebrow {
  display: block;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-ytd-chart__title {
  margin: 2px 0 0;
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-ytd-chart__controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-cmp-seg {
  display: inline-flex;
  flex-wrap: wrap;
  padding: 2px;
  border-radius: var(--radius-sm);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-cmp-seg__btn {
  border: 0;
  background: transparent;
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-caption);
  font-weight: 600;
  padding: 5px 10px;
  border-radius: var(--radius-xs);
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-cmp-seg__btn--active {
  background-color: var(--bg-surface);
  color: var(--brand-primary);
  box-shadow: var(--shadow-xs);
}

.sb-ytd-chart__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-ytd-chart__subbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.sb-ytd-legend {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1-5);
}

.sb-ytd-legend__pill {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  min-height: 28px;
  padding: 0 var(--space-2-5);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: var(--text-caption);
  font-weight: 600;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-ytd-legend__pill--hidden {
  opacity: 0.45;
  text-decoration: line-through;
}

.sb-ytd-legend__dot {
  width: 8px;
  height: 8px;
  border-radius: var(--radius-pill);
  flex-shrink: 0;
}

.sb-ytd-canvas {
  position: relative;
  width: 100%;
  height: 240px;
}

@media (min-width: 768px) {
  .sb-ytd-canvas {
    height: 280px;
  }
}

.sb-ytd-table-wrap {
  overflow-x: auto;
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
}

.sb-ytd-table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--text-mono-table);
}

.sb-ytd-table th,
.sb-ytd-table td {
  padding: var(--space-2) var(--space-3);
  border-bottom: 1px solid var(--border-hairline);
  text-align: left;
  color: var(--text-primary);
}

.sb-ytd-table th {
  background-color: var(--bg-subtle);
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--text-secondary);
}

.sb-ytd-table th.num,
.sb-ytd-table td.num {
  text-align: right;
}

.sb-ytd-table tbody tr:last-child td {
  border-bottom: 0;
}

@media (pointer: coarse) {
  .sb-cmp-seg__btn,
  .sb-ytd-legend__pill {
    min-height: var(--space-11);
  }
}
</style>
