<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  CategoryScale,
  Chart as ChartJS,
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
import { BaseBadge, BaseButton, BaseCard } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import { formatShortDate } from '@/lib/format';
import {
  buildBaseTooltipAndScales,
  createAcwrRiskBandsPlugin,
  readChartThemePalette,
} from '../chartTheme';
import type { ReadinessTrendPoint, UiBadgeTone } from '../types';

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
  Tooltip,
  Legend,
);

const { isDark } = useTheme();
const showTable = ref(false);

const palette = computed(() => readChartThemePalette(isDark.value));

const riskBandsPlugin = createAcwrRiskBandsPlugin(() => palette.value);

const latestPoint = computed<ReadinessTrendPoint | null>(() => {
  if (props.points.length === 0) return null;
  return props.points[props.points.length - 1] ?? null;
});

function classifyAcwr(acwr: number): { label: string; tone: UiBadgeTone } {
  if (acwr < 0.8) return { label: 'Underload', tone: 'info' };
  if (acwr <= 1.3) return { label: 'Sweet Spot', tone: 'ready' };
  if (acwr <= 1.5) return { label: 'Caution', tone: 'caution' };
  return { label: 'High Risk', tone: 'rest' };
}

const latestAcwr = computed<number | null>(() => latestPoint.value?.acwr ?? null);

const latestZone = computed<{ label: string; tone: UiBadgeTone }>(() => {
  const value = latestAcwr.value;
  return value !== null ? classifyAcwr(value) : { label: 'No data', tone: 'neutral' };
});

const chartAriaLabel = computed<string>(() => {
  const latest = latestPoint.value;
  if (!latest) {
    return 'ACWR Risk Zone Chart with no data loaded.';
  }
  if (latest.acwr === null) {
    return `Acute to Chronic Workload Ratio over ${props.points.length} days: ACWR unavailable until 28 days of history are logged.`;
  }
  return `Acute to Chronic Workload Ratio over ${props.points.length} days: latest ACWR ${latest.acwr.toFixed(2)} in ${latestZone.value.label} zone.`;
});

function acwrPointColor(
  acwr: number | null,
  pal: ReturnType<typeof readChartThemePalette>,
): string {
  if (acwr === null) return 'transparent';
  if (acwr < 0.8) return pal.seriesTsb;
  if (acwr <= 1.3) return pal.signalReady;
  if (acwr <= 1.5) return pal.signalCaution;
  return pal.signalRest;
}

const chartData = computed<ChartData<'line', (number | null)[], string>>(() => {
  const pal = palette.value;
  const labels = props.points.map((p) => formatShortDate(p.date));
  const pointColors = props.points.map((p) => acwrPointColor(p.acwr, pal));
  const pointRadii = props.points.map((p) => (p.acwr === null ? 0 : 3.5));

  return {
    labels,
    datasets: [
      {
        label: 'ACWR',
        data: props.points.map((p) => p.acwr),
        borderColor: pal.textPrimary,
        borderWidth: 2,
        tension: 0.2,
        spanGaps: false,
        pointRadius: pointRadii,
        pointHoverRadius: 5.5,
        pointBackgroundColor: pointColors,
        pointBorderColor: pal.bgSurface,
        pointBorderWidth: 1.5,
        fill: false,
      },
    ],
  };
});

const chartOptions = computed<ChartOptions<'line'>>(() => {
  const pal = palette.value;
  const base = buildBaseTooltipAndScales(pal);
  const maxAcwr = props.points.reduce(
    (m, p) => (p.acwr !== null && Number.isFinite(p.acwr) ? Math.max(m, p.acwr) : m),
    1.6,
  );
  const yMax = Math.max(1.8, Math.round((maxAcwr + 0.15) * 10) / 10);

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
        min: 0.4,
        max: yMax,
        grid: base.yGridStyle,
        border: { display: false },
        ticks: {
          ...base.yTickStyle,
          callback: (value) => Number(value).toFixed(2),
        },
      },
    },
  };
});

const recentTableRows = computed(() => [...props.points].slice(-10).reverse());
</script>

<template>
  <BaseCard class="sb-acwr-card">
    <template #header>
      <div class="sb-acwr-card__header">
        <div>
          <span class="sb-acwr-card__eyebrow">Workload Ramp</span>
          <h2 class="sb-acwr-card__title">
            <span>ACWR Risk Zones</span>
            <TermInfoPopover term-id="acwr" />
          </h2>
        </div>

        <div class="sb-acwr-card__right">
          <BaseBadge v-if="latestPoint" :tone="latestZone.tone" dot>
            <span class="font-telemetry">{{
              latestAcwr !== null ? latestAcwr.toFixed(2) : '—'
            }}</span>
            <span>{{ latestZone.label }}</span>
          </BaseBadge>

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

    <div class="sb-acwr-card__body">
      <div
        class="sb-chart-canvas-wrap"
        :style="{ height: `${height}px` }"
        role="img"
        :aria-label="chartAriaLabel"
      >
        <Line :data="chartData" :options="chartOptions" :plugins="[riskBandsPlugin]" />
      </div>

      <div v-if="showTable" class="sb-chart-table-wrap">
        <table class="sb-chart-table">
          <thead>
            <tr>
              <th scope="col">Date</th>
              <th scope="col" class="num">ACWR</th>
              <th scope="col">Zone</th>
              <th scope="col" class="num">ATL / CTL</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in recentTableRows" :key="row.date">
              <td class="font-telemetry">{{ row.date }}</td>
              <td class="font-telemetry num">
                {{ row.acwr !== null ? row.acwr.toFixed(2) : '—' }}
              </td>
              <td>{{ row.acwr !== null ? classifyAcwr(row.acwr).label : '—' }}</td>
              <td class="font-telemetry num">
                {{ row.atl.toFixed(1) }} / {{ row.ctl.toFixed(1) }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-acwr-card__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-3);
}

.sb-acwr-card__eyebrow {
  display: block;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-acwr-card__title {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  margin-top: 2px;
}

.sb-acwr-card__right {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-acwr-card__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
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
</style>
