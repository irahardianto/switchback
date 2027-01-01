<script setup lang="ts">
import { BaseCard } from '@/components/ui';
import {
  formatBpm,
  formatDistance,
  formatDuration,
  formatPace,
  formatSwimPace,
  formatWatts,
} from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import type { ActivityLap, ActivitySport } from '../types';

interface Props {
  laps: readonly ActivityLap[];
  sport: ActivitySport;
  units?: UnitSystem | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
});

function formatLapDistance(meters: number | null): string {
  if (meters === null || meters <= 0) return '—';
  if (props.sport === 'swimming') return `${Math.round(meters)} m`;
  return formatDistance(meters, props.units);
}

function formatLapIntensity(lap: ActivityLap): string {
  if (props.sport === 'cycling' && lap.avg_power_watts !== null) {
    return formatWatts(lap.avg_power_watts);
  }
  if (props.sport === 'swimming' && lap.avg_pace_sec_per_km !== null) {
    return formatSwimPace(lap.avg_pace_sec_per_km / 10);
  }
  if (lap.avg_pace_sec_per_km !== null) {
    return formatPace(lap.avg_pace_sec_per_km, props.units);
  }
  if (lap.avg_power_watts !== null) {
    return formatWatts(lap.avg_power_watts);
  }
  return '—';
}
</script>

<template>
  <BaseCard padding="none">
    <template #header>
      <div class="sb-laps-hdr">
        <h2 class="sb-laps-hdr__title">Laps &amp; Splits</h2>
        <span class="sb-laps-hdr__count font-telemetry">{{ laps.length }}</span>
      </div>
    </template>

    <div v-if="laps.length > 0" class="sb-laps-wrap">
      <table class="sb-laps-table">
        <thead>
          <tr>
            <th scope="col">Lap</th>
            <th scope="col" class="sb-laps-table__num">Time</th>
            <th scope="col" class="sb-laps-table__num">Dist</th>
            <th scope="col" class="sb-laps-table__num">Pace / Power</th>
            <th scope="col" class="sb-laps-table__num">Avg HR</th>
          </tr>
        </thead>
        <tbody class="font-telemetry">
          <tr v-for="lap in laps" :key="lap.lap_number">
            <td>#{{ lap.lap_number }}</td>
            <td class="sb-laps-table__num">{{ formatDuration(lap.duration_sec) }}</td>
            <td class="sb-laps-table__num">{{ formatLapDistance(lap.distance_m) }}</td>
            <td class="sb-laps-table__num">{{ formatLapIntensity(lap) }}</td>
            <td class="sb-laps-table__num">{{ formatBpm(lap.avg_hr_bpm) }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <p v-else class="sb-laps-empty">No lap splits recorded for this session.</p>
  </BaseCard>
</template>

<style scoped>
.sb-laps-hdr {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.sb-laps-hdr__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-laps-hdr__count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 24px;
  height: 22px;
  padding: 0 var(--space-2);
  border-radius: var(--radius-pill);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
  font-size: var(--text-caption);
  color: var(--text-secondary);
}

.sb-laps-wrap {
  max-height: 320px;
  overflow: auto;
}

.sb-laps-table {
  width: 100%;
  border-collapse: collapse;
  text-align: left;
  font-size: var(--text-mono-table);
}

.sb-laps-table th {
  position: sticky;
  top: 0;
  padding: var(--space-2-5) var(--space-4);
  background-color: var(--bg-subtle);
  border-bottom: 1px solid var(--border-hairline);
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-secondary);
  white-space: nowrap;
}

.sb-laps-table td {
  padding: var(--space-2-5) var(--space-4);
  border-bottom: 1px solid var(--border-hairline);
  color: var(--text-primary);
  white-space: nowrap;
}

.sb-laps-table tr:last-child td {
  border-bottom: 0;
}

.sb-laps-table__num {
  text-align: right;
}

.sb-laps-empty {
  margin: 0;
  padding: var(--space-5);
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}
</style>
