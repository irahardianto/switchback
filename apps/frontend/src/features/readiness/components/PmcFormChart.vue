<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  BarController,
  BarElement,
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
import { Chart } from 'vue-chartjs';
import { Table2 } from 'lucide-vue-next';
import { useTheme } from '@/composables/useTheme';
import { BaseButton, BaseCard } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import { formatDelta, formatShortDate } from '@/lib/format';
import { buildBaseTooltipAndScales, colorWithAlpha, readChartThemePalette } from '../chartTheme';
import type { ReadinessTrendPoint } from '../types';

interface Props {
  points: readonly ReadinessTrendPoint[];
  height?: number | undefined;
  selectedDays?: number | undefined;
  showWindowToggle?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  height: 240,
  selectedDays: 30,
  showWindowToggle: false,
});

const emit = defineEmits<{
  'update:days': [days: 42 | 90];
}>();

ChartJS.register(
  CategoryScale,
  LinearScale,
  PointElement,
  LineElement,
  BarElement,
  LineController,
  BarController,
  Filler,
  Tooltip,
  Legend,
);

const { isDark } = useTheme();
const showCtl = ref(true);
const showAtl = ref(true);
const showTsb = ref(true);
const showTable = ref(false);

const palette = computed(() => readChartThemePalette(isDark.value));

const latestPoint = computed<ReadinessTrendPoint | null>(() => {
  if (props.points.length === 0) return null;
  return props.points[props.points.length - 1] ?? null;
});

const chartAriaLabel = computed<string>(() => {
  const latest = latestPoint.value;
  if (!latest) {
    return 'Performance Management Chart with no data loaded.';
  }
  return `Performance Management Chart over ${props.points.length} days: CTL ${latest.ctl.toFixed(1)}, ATL ${latest.atl.toFixed(1)}, TSB ${latest.tsb.toFixed(1)}.`;
});

const chartData = computed<ChartData<'bar' | 'line', number[], string>>(() => {
  const pal = palette.value;
  const labels = props.points.map((p) => formatShortDate(p.date));

  const tsbColors = props.points.map((p) =>
    p.tsb < -20 ? colorWithAlpha(pal.signalRest, 0.24) : colorWithAlpha(pal.seriesTsb, 0.28),
  );
  const tsbBorders = props.points.map((p) =>
    p.tsb < -20 ? colorWithAlpha(pal.signalRest, 0.75) : colorWithAlpha(pal.seriesTsb, 0.75),
  );

  return {
    labels,
    datasets: [
      {
        type: 'line',
        label: 'CTL (Fitness)',
        data: props.points.map((p) => p.ctl),
        yAxisID: 'y',
        borderColor: pal.seriesCtl,
        backgroundColor: pal.seriesCtl,
        borderWidth: 2.25,
        tension: 0.25,
        pointRadius: 0,
        pointHoverRadius: 4,
        hidden: !showCtl.value,
      },
      {
        type: 'line',
        label: 'ATL (Fatigue)',
        data: props.points.map((p) => p.atl),
        yAxisID: 'y',
        borderColor: pal.seriesAtl,
        backgroundColor: pal.seriesAtl,
        borderWidth: 1.75,
        borderDash: [5, 3],
        tension: 0.25,
        pointRadius: 0,
        pointHoverRadius: 3.5,
        hidden: !showAtl.value,
      },
      {
        type: 'bar',
        label: 'TSB (Form)',
        data: props.points.map((p) => p.tsb),
        yAxisID: 'y1',
        backgroundColor: tsbColors,
        borderColor: tsbBorders,
        borderWidth: 1,
        borderRadius: 2,
        hidden: !showTsb.value,
      },
    ],
  };
});

const chartOptions = computed<ChartOptions<'bar' | 'line'>>(() => {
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
      tooltip: base.tooltip,
    },
    scales: {
      x: base.xScale,
      y: {
        type: 'linear',
        position: 'left',
        grid: base.yGridStyle,
        border: { display: false },
        ticks: base.yTickStyle,
      },
      y1: {
        type: 'linear',
        position: 'right',
        grid: { display: false },
        border: { display: false },
        ticks: base.yTickStyle,
      },
    },
  };
});

const recentTableRows = computed(() => [...props.points].slice(-10).reverse());
</script>

<template>
  <BaseCard class="sb-pmc-card">
    <template #header>
      <div class="sb-pmc-card__header">
        <div>
          <span class="sb-pmc-card__eyebrow">Performance Management</span>
          <h2 class="sb-pmc-card__title">Fitness, Fatigue &amp; Form (CTL / ATL / TSB)</h2>
        </div>

        <div class="sb-pmc-card__controls">
          <div
            v-if="showWindowToggle"
            class="sb-seg-toggle"
            role="radiogroup"
            aria-label="PMC chart window"
          >
            <button
              type="button"
              :class="['sb-seg-toggle__btn', { 'sb-seg-toggle__btn--active': selectedDays === 42 }]"
              :aria-checked="selectedDays === 42"
              role="radio"
              @click="emit('update:days', 42)"
            >
              42d
            </button>
            <button
              type="button"
              :class="['sb-seg-toggle__btn', { 'sb-seg-toggle__btn--active': selectedDays === 90 }]"
              :aria-checked="selectedDays === 90"
              role="radio"
              @click="emit('update:days', 90)"
            >
              90d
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

    <div class="sb-pmc-card__body">
      <div class="sb-legend" aria-label="Toggle chart series">
        <div class="sb-legend__group">
          <button
            type="button"
            :class="['sb-legend__pill', { 'sb-legend__pill--muted': !showCtl }]"
            :aria-pressed="showCtl"
            @click="showCtl = !showCtl"
          >
            <span class="sb-legend__line sb-legend__line--ctl" aria-hidden="true" />
            <span>CTL</span>
            <span v-if="latestPoint" class="font-telemetry sb-legend__val">{{
              latestPoint.ctl.toFixed(1)
            }}</span>
          </button>
          <TermInfoPopover term-id="ctl" />
        </div>

        <div class="sb-legend__group">
          <button
            type="button"
            :class="['sb-legend__pill', { 'sb-legend__pill--muted': !showAtl }]"
            :aria-pressed="showAtl"
            @click="showAtl = !showAtl"
          >
            <span class="sb-legend__line sb-legend__line--atl" aria-hidden="true" />
            <span>ATL</span>
            <span v-if="latestPoint" class="font-telemetry sb-legend__val">{{
              latestPoint.atl.toFixed(1)
            }}</span>
          </button>
          <TermInfoPopover term-id="atl" />
        </div>

        <div class="sb-legend__group">
          <button
            type="button"
            :class="['sb-legend__pill', { 'sb-legend__pill--muted': !showTsb }]"
            :aria-pressed="showTsb"
            @click="showTsb = !showTsb"
          >
            <span class="sb-legend__swatch sb-legend__swatch--tsb" aria-hidden="true" />
            <span>TSB</span>
            <span v-if="latestPoint" class="font-telemetry sb-legend__val">{{
              formatDelta(latestPoint.tsb, 1)
            }}</span>
          </button>
          <TermInfoPopover term-id="tsb" />
        </div>
      </div>

      <div
        class="sb-chart-canvas-wrap"
        :style="{ height: `${height}px` }"
        role="img"
        :aria-label="chartAriaLabel"
      >
        <Chart type="bar" :data="chartData" :options="chartOptions" />
      </div>

      <div v-if="showTable" class="sb-chart-table-wrap">
        <table class="sb-chart-table">
          <thead>
            <tr>
              <th scope="col">Date</th>
              <th scope="col" class="num">CTL</th>
              <th scope="col" class="num">ATL</th>
              <th scope="col" class="num">TSB</th>
              <th scope="col" class="num">Daily Load</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in recentTableRows" :key="row.date">
              <td class="font-telemetry">{{ row.date }}</td>
              <td class="font-telemetry num">{{ row.ctl.toFixed(1) }}</td>
              <td class="font-telemetry num">{{ row.atl.toFixed(1) }}</td>
              <td class="font-telemetry num">{{ formatDelta(row.tsb, 1) }}</td>
              <td class="font-telemetry num">{{ row.daily_load.toFixed(0) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-pmc-card__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-3);
}

.sb-pmc-card__eyebrow {
  display: block;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-pmc-card__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  margin-top: 2px;
}

.sb-pmc-card__controls {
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

.sb-pmc-card__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-legend {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2-5);
}

.sb-legend__group {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
}

.sb-legend__pill {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  padding: 4px 10px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--text-primary);
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-legend__pill--muted {
  opacity: 0.48;
}

.sb-legend__line {
  width: 14px;
  height: 2px;
  border-radius: 1px;
}

.sb-legend__line--ctl {
  background-color: var(--series-ctl);
}

.sb-legend__line--atl {
  border-top: 2px dashed var(--series-atl);
  height: 0;
}

.sb-legend__swatch {
  width: 10px;
  height: 10px;
  border-radius: 2px;
}

.sb-legend__swatch--tsb {
  background-color: var(--series-tsb);
  opacity: 0.65;
}

.sb-legend__val {
  color: var(--text-secondary);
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

  .sb-legend {
    gap: var(--space-3-5);
  }

  .sb-legend__group {
    gap: var(--space-2-5);
  }

  .sb-legend__pill {
    min-height: 36px;
  }
}
</style>
