<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  CategoryScale,
  Chart as ChartJS,
  Filler,
  Legend,
  LineElement,
  LinearScale,
  PointElement,
  Tooltip,
} from 'chart.js';
import type { ChartData, ChartOptions } from 'chart.js';
import { Line } from 'vue-chartjs';
import { Info, Table, Upload } from 'lucide-vue-next';
import { BaseButton, BaseCard } from '@/components/ui';
import { useTheme } from '@/composables/useTheme';
import { formatDuration } from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import type { ActivitySport, ActivityStreamsResponse } from '../types';

interface Props {
  streams: ActivityStreamsResponse;
  sport: ActivitySport;
  units?: UnitSystem | undefined;
  allowUpload?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
  allowUpload: false,
});

const emit = defineEmits<{
  uploadFit: [];
}>();

ChartJS.register(CategoryScale, LinearScale, PointElement, LineElement, Tooltip, Legend, Filler);

const { isDark } = useTheme();
const showDataTable = ref(false);

interface StreamPalette {
  readonly grid: string;
  readonly axis: string;
  readonly textPrimary: string;
  readonly textSecondary: string;
  readonly textMuted: string;
  readonly bgElevated: string;
  readonly borderStrong: string;
  readonly hr: string;
  readonly power: string;
  readonly speed: string;
  readonly altitude: string;
  readonly cadence: string;
}

function readToken(style: CSSStyleDeclaration | null, name: string, fallback: string): string {
  const value = style?.getPropertyValue(name).trim();
  return value || fallback;
}

const palette = computed<StreamPalette>(() => {
  // Touch isDark.value so computed re-evaluates on light/dark theme toggle.
  const dark = isDark.value;
  const style =
    typeof window !== 'undefined' && typeof document !== 'undefined'
      ? window.getComputedStyle(document.documentElement)
      : null;

  return {
    grid: readToken(style, '--chart-grid', dark ? 'hsl(153, 14%, 16%)' : 'hsl(45, 16%, 91%)'),
    axis: readToken(style, '--chart-axis-line', dark ? 'hsl(154, 14%, 23%)' : 'hsl(216, 12%, 85%)'),
    textPrimary: readToken(
      style,
      '--text-primary',
      dark ? 'hsl(140, 9%, 94%)' : 'hsl(206, 23%, 12%)',
    ),
    textSecondary: readToken(
      style,
      '--text-secondary',
      dark ? 'hsl(150, 7%, 73%)' : 'hsl(207, 13%, 33%)',
    ),
    textMuted: readToken(style, '--text-muted', dark ? 'hsl(152, 7%, 58%)' : 'hsl(207, 9%, 42%)'),
    bgElevated: readToken(style, '--bg-elevated', dark ? 'hsl(153, 15%, 15%)' : 'hsl(0, 0%, 100%)'),
    borderStrong: readToken(
      style,
      '--border-strong',
      dark ? 'hsl(157, 14%, 25%)' : 'hsl(212, 13%, 82%)',
    ),
    hr: readToken(style, '--series-rhr', dark ? 'hsl(4, 65%, 66%)' : 'hsl(4, 49%, 49%)'),
    power: readToken(style, '--series-bike', dark ? 'hsl(205, 55%, 63%)' : 'hsl(205, 52%, 35%)'),
    speed: readToken(style, '--series-run', dark ? 'hsl(160, 40%, 50%)' : 'hsl(162, 50%, 25%)'),
    altitude: readToken(style, '--series-ctl', dark ? 'hsl(160, 40%, 50%)' : 'hsl(162, 50%, 25%)'),
    cadence: readToken(
      style,
      '--series-strength',
      dark ? 'hsl(26, 25%, 63%)' : 'hsl(25, 18%, 35%)',
    ),
  };
});

interface StreamChannel {
  readonly id: 'hr' | 'power' | 'speed' | 'altitude' | 'cadence';
  readonly title: string;
  readonly unit: string;
  readonly color: string;
  readonly fillWash: boolean;
  readonly values: readonly (number | null)[];
}

function hasData(series: readonly (number | null)[]): boolean {
  return series.some((v) => v !== null && Number.isFinite(v));
}

function convertSpeedValues(
  speedsMps: readonly (number | null)[],
  units: UnitSystem,
): readonly (number | null)[] {
  const factor = units === 'imperial' ? 2.23694 : 3.6;
  return speedsMps.map((val) => (val !== null ? Number((val * factor).toFixed(2)) : null));
}

function convertAltitudeValues(
  altMeters: readonly (number | null)[],
  units: UnitSystem,
): readonly (number | null)[] {
  if (units !== 'imperial') {
    return altMeters;
  }
  return altMeters.map((val) => (val !== null ? Math.round(val * 3.28084) : null));
}

const labels = computed(() => props.streams.timestamps_sec.map((sec) => formatDuration(sec)));

const channels = computed<readonly StreamChannel[]>(() => {
  const p = palette.value;
  const result: StreamChannel[] = [];

  if (hasData(props.streams.heart_rate_bpm)) {
    result.push({
      id: 'hr',
      title: 'Heart Rate',
      unit: 'bpm',
      color: p.hr,
      fillWash: false,
      values: props.streams.heart_rate_bpm,
    });
  }

  if (hasData(props.streams.power_watts)) {
    result.push({
      id: 'power',
      title: 'Power',
      unit: 'W',
      color: p.power,
      fillWash: false,
      values: props.streams.power_watts,
    });
  } else if (hasData(props.streams.speed_mps)) {
    result.push({
      id: 'speed',
      title: 'Speed',
      unit: props.units === 'imperial' ? 'mph' : 'km/h',
      color: p.speed,
      fillWash: false,
      values: convertSpeedValues(props.streams.speed_mps, props.units),
    });
  }

  if (hasData(props.streams.altitude_m)) {
    result.push({
      id: 'altitude',
      title: 'Elevation',
      unit: props.units === 'imperial' ? 'ft' : 'm',
      color: p.altitude,
      fillWash: true,
      values: convertAltitudeValues(props.streams.altitude_m, props.units),
    });
  }

  if (hasData(props.streams.cadence)) {
    const unit = props.sport === 'cycling' ? 'rpm' : 'spm';
    result.push({
      id: 'cadence',
      title: 'Cadence',
      unit,
      color: p.cadence,
      fillWash: false,
      values: props.streams.cadence,
    });
  }

  return result;
});

function buildChartData(channel: StreamChannel): ChartData<'line'> {
  return {
    labels: labels.value,
    datasets: [
      {
        label: `${channel.title} (${channel.unit})`,
        data: [...channel.values],
        borderColor: channel.color,
        backgroundColor: channel.fillWash ? `${channel.color}1a` : 'transparent',
        borderWidth: 1.75,
        pointRadius: 0,
        pointHoverRadius: 4,
        tension: 0.2,
        fill: channel.fillWash,
        spanGaps: true,
      },
    ],
  };
}

function buildChartOptions(channel: StreamChannel): ChartOptions<'line'> {
  const p = palette.value;
  return {
    responsive: true,
    maintainAspectRatio: false,
    animation: { duration: 240 },
    interaction: {
      mode: 'index',
      intersect: false,
    },
    plugins: {
      legend: { display: false },
      tooltip: {
        backgroundColor: p.bgElevated,
        borderColor: p.borderStrong,
        borderWidth: 1,
        cornerRadius: 8,
        padding: 10,
        titleColor: p.textPrimary,
        bodyColor: p.textSecondary,
        titleFont: { family: "'Instrument Sans', sans-serif", size: 12, weight: 600 },
        bodyFont: { family: "'JetBrains Mono', monospace", size: 12, weight: 500 },
        displayColors: false,
        callbacks: {
          label: (ctx) => {
            const val = ctx.parsed.y;
            return val !== null ? `${channel.title}: ${val} ${channel.unit}` : '—';
          },
        },
      },
    },
    scales: {
      x: {
        grid: { display: false },
        border: { color: p.axis },
        ticks: {
          color: p.textMuted,
          font: { family: "'Plus Jakarta Sans', sans-serif", size: 11, weight: 500 },
          maxTicksLimit: 6,
          maxRotation: 0,
        },
      },
      y: {
        grid: { color: p.grid, lineWidth: 1 },
        border: { display: false },
        ticks: {
          color: p.textMuted,
          font: { family: "'JetBrains Mono', monospace", size: 11, weight: 500 },
          maxTicksLimit: 5,
        },
      },
    },
  };
}

function latestOrAvg(values: readonly (number | null)[]): string {
  const numeric = values.filter((v): v is number => v !== null && Number.isFinite(v));
  if (numeric.length === 0) return '—';
  const sum = numeric.reduce((a, b) => a + b, 0);
  const avg = sum / numeric.length;
  return Number.isInteger(avg) ? String(avg) : avg.toFixed(1);
}

interface StreamTableRow {
  readonly time: string;
  readonly hr: string;
  readonly power: string;
  readonly speed: string;
  readonly altitude: string;
  readonly cadence: string;
}

function formatRoundedCell(value: number | null | undefined): string {
  return value !== null && value !== undefined ? String(Math.round(value)) : '—';
}

function formatFixedCell(value: number | null | undefined, digits: number): string {
  return value !== null && value !== undefined ? value.toFixed(digits) : '—';
}

function buildTableRow(
  streams: ActivityStreamsResponse,
  index: number,
  timeSec: number,
): StreamTableRow {
  return {
    time: formatDuration(timeSec),
    hr: formatRoundedCell(streams.heart_rate_bpm[index]),
    power: formatRoundedCell(streams.power_watts[index]),
    speed: formatFixedCell(streams.speed_mps[index], 2),
    altitude: formatFixedCell(streams.altitude_m[index], 1),
    cadence: formatRoundedCell(streams.cadence[index]),
  };
}

const tableRows = computed<StreamTableRow[]>(() => {
  const step = Math.max(1, Math.floor(props.streams.timestamps_sec.length / 12));
  const rows: StreamTableRow[] = [];
  for (let i = 0; i < props.streams.timestamps_sec.length; i += step) {
    const t = props.streams.timestamps_sec[i];
    if (t !== undefined) {
      rows.push(buildTableRow(props.streams, i, t));
    }
  }
  return rows;
});
</script>

<template>
  <BaseCard v-if="channels.length === 0" variant="subtle" padding="sm">
    <div class="sb-streams-empty">
      <Info :size="16" class="sb-streams-empty__icon" aria-hidden="true" />
      <p class="sb-streams-empty__text">
        FIT file parsed, but no continuous telemetry channels (HR, power, speed, elevation, or
        cadence) were recorded for this activity.
      </p>
      <BaseButton v-if="allowUpload" variant="secondary" size="sm" @click="emit('uploadFit')">
        <template #leading>
          <Upload :size="14" aria-hidden="true" />
        </template>
        Upload .fit file
      </BaseButton>
    </div>
  </BaseCard>

  <BaseCard v-else>
    <template #header>
      <div class="sb-streams-hdr">
        <div>
          <h2 class="sb-streams-hdr__title">Telemetry Streams</h2>
          <p class="sb-streams-hdr__sub font-telemetry">
            {{ streams.sample_count }} samples (from {{ streams.original_sample_count }}s)
          </p>
        </div>

        <BaseButton
          variant="ghost"
          size="sm"
          :aria-expanded="showDataTable"
          @click="showDataTable = !showDataTable"
        >
          <template #leading>
            <Table :size="15" aria-hidden="true" />
          </template>
          {{ showDataTable ? 'Hide data table' : 'Show data table' }}
        </BaseButton>
      </div>
    </template>

    <div class="sb-streams-stack">
      <section
        v-for="channel in channels"
        :key="channel.id"
        class="sb-stream-panel"
        :aria-label="`${channel.title} telemetry chart`"
      >
        <div class="sb-stream-panel__top">
          <div class="sb-stream-panel__label-wrap">
            <span
              class="sb-stream-panel__swatch"
              :style="{ backgroundColor: channel.color }"
              aria-hidden="true"
            />
            <span class="sb-stream-panel__label">{{ channel.title }}</span>
          </div>
          <span class="sb-stream-panel__avg font-telemetry">
            Avg {{ latestOrAvg(channel.values) }} {{ channel.unit }}
          </span>
        </div>

        <div
          class="sb-stream-panel__canvas"
          role="img"
          :aria-label="`${channel.title} stream averaging ${latestOrAvg(channel.values)} ${channel.unit} across ${streams.sample_count} samples.`"
        >
          <Line :data="buildChartData(channel)" :options="buildChartOptions(channel)" />
        </div>
      </section>
    </div>

    <div v-if="showDataTable" class="sb-streams-table-wrap">
      <table class="sb-streams-table">
        <thead>
          <tr>
            <th scope="col">Time</th>
            <th scope="col" class="sb-streams-table__num">HR (bpm)</th>
            <th scope="col" class="sb-streams-table__num">Power (W)</th>
            <th scope="col" class="sb-streams-table__num">Speed (m/s)</th>
            <th scope="col" class="sb-streams-table__num">Elev (m)</th>
            <th scope="col" class="sb-streams-table__num">Cadence</th>
          </tr>
        </thead>
        <tbody class="font-telemetry">
          <tr v-for="row in tableRows" :key="row.time">
            <td>{{ row.time }}</td>
            <td class="sb-streams-table__num">{{ row.hr }}</td>
            <td class="sb-streams-table__num">{{ row.power }}</td>
            <td class="sb-streams-table__num">{{ row.speed }}</td>
            <td class="sb-streams-table__num">{{ row.altitude }}</td>
            <td class="sb-streams-table__num">{{ row.cadence }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-streams-empty {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.sb-streams-empty__icon {
  color: var(--signal-info);
  flex-shrink: 0;
}

.sb-streams-empty__text {
  flex: 1;
  min-width: 200px;
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-streams-hdr {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  width: 100%;
}

.sb-streams-hdr__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-streams-hdr__sub {
  margin: 2px 0 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-streams-stack {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-stream-panel {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding-bottom: var(--space-3);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-stream-panel:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}

.sb-stream-panel__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-stream-panel__label-wrap {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-stream-panel__swatch {
  width: 10px;
  height: 3px;
  border-radius: var(--radius-pill);
}

.sb-stream-panel__label {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-stream-panel__avg {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-stream-panel__canvas {
  position: relative;
  height: 180px;
  width: 100%;
}

.sb-streams-table-wrap {
  margin-top: var(--space-4);
  padding-top: var(--space-4);
  border-top: 1px solid var(--border-hairline);
  overflow-x: auto;
}

.sb-streams-table {
  width: 100%;
  border-collapse: collapse;
  text-align: left;
  font-size: var(--text-mono-table);
}

.sb-streams-table th {
  padding: var(--space-2) var(--space-3);
  background-color: var(--bg-subtle);
  border-bottom: 1px solid var(--border-hairline);
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-secondary);
}

.sb-streams-table td {
  padding: var(--space-2) var(--space-3);
  border-bottom: 1px solid var(--border-hairline);
  color: var(--text-primary);
}

.sb-streams-table__num {
  text-align: right;
}
</style>
