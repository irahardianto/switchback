<script setup lang="ts">
import { computed } from 'vue';
import { Activity, Bike, Footprints, Waves } from 'lucide-vue-next';
import { BaseBadge, BaseCard } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import { formatDelta, formatDuration, formatPace, formatSwimPace, formatWatts } from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import type { TelemetryBenchmarksResponse } from '../types';

interface Props {
  benchmarks: TelemetryBenchmarksResponse;
  units?: UnitSystem | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
});

const vo2DeltaText = computed(() => {
  const delta = props.benchmarks.general_health.vo2_max_delta_30d;
  if (delta === null) return null;
  return `${formatDelta(delta, 1)} (30d)`;
});

const hrvStabilityPct = computed(() => {
  const idx = props.benchmarks.general_health.hrv_stability_index;
  if (idx === null) return '—';
  return `${Math.round(idx * 100)}%`;
});
</script>

<template>
  <BaseCard as="section" aria-labelledby="benchmarks-heading">
    <template #header>
      <div class="sb-bench-strip__header">
        <div>
          <p class="sb-bench-strip__eyebrow">Deterministic Sports Engine</p>
          <h2 id="benchmarks-heading" class="sb-bench-strip__title">
            Multi-Sport Benchmark Projections
          </h2>
        </div>
        <BaseBadge tone="neutral">VDOT · FTP · CSS · VO2</BaseBadge>
      </div>
    </template>

    <div class="sb-bench-strip__grid">
      <!-- Running VDOT / Riegel Predictions -->
      <div class="sb-bench-panel">
        <div class="sb-bench-panel__top">
          <div class="sb-bench-panel__sport">
            <Footprints
              :size="16"
              class="sb-bench-panel__icon sb-bench-panel__icon--run"
              aria-hidden="true"
            />
            <span class="sb-bench-panel__name">Running</span>
          </div>
          <span class="font-telemetry sb-bench-panel__kpi">
            <span>VDOT {{ benchmarks.running?.vdot?.toFixed(1) ?? '—' }}</span>
            <TermInfoPopover term-id="vdot" />
          </span>
        </div>

        <dl
          v-if="benchmarks.running && benchmarks.running.predictions.length > 0"
          class="sb-bench-list"
        >
          <div
            v-for="pred in benchmarks.running.predictions"
            :key="pred.distance_label"
            class="sb-bench-list__row"
          >
            <dt class="sb-bench-list__label">{{ pred.distance_label }}</dt>
            <dd class="font-telemetry sb-bench-list__val">
              <span>{{ formatDuration(pred.projected_time_sec) }}</span>
              <span class="sb-bench-list__sub">{{ formatPace(pred.pace_sec_per_km, units) }}</span>
            </dd>
          </div>
        </dl>
        <p v-else class="sb-bench-empty">No qualifying running effort recorded yet.</p>
      </div>

      <!-- Cycling FTP & Power Curve -->
      <div class="sb-bench-panel">
        <div class="sb-bench-panel__top">
          <div class="sb-bench-panel__sport">
            <Bike
              :size="16"
              class="sb-bench-panel__icon sb-bench-panel__icon--bike"
              aria-hidden="true"
            />
            <span class="sb-bench-panel__name">Cycling</span>
          </div>
          <span class="font-telemetry sb-bench-panel__kpi">
            <span>
              FTP {{ formatWatts(benchmarks.cycling.estimated_ftp_watts) }}
              <span class="sb-bench-panel__subkpi">
                ({{ benchmarks.cycling.w_per_kg?.toFixed(2) ?? '—' }} W/kg)
              </span>
            </span>
            <TermInfoPopover term-id="ftp" />
          </span>
        </div>

        <div v-if="benchmarks.cycling.power_curve.length > 0" class="sb-power-curve">
          <div
            v-for="pt in benchmarks.cycling.power_curve"
            :key="pt.duration_sec"
            class="sb-power-curve__chip"
          >
            <span class="font-telemetry sb-power-curve__dur">{{ pt.label }}</span>
            <span class="font-telemetry sb-power-curve__watts">{{ Math.round(pt.watts) }} W</span>
            <span class="font-telemetry sb-power-curve__wkg">
              {{ pt.w_per_kg !== null ? pt.w_per_kg.toFixed(2) : '—' }}
            </span>
          </div>
        </div>
        <p v-else class="sb-bench-empty">No cycling power curve recorded yet.</p>
      </div>

      <!-- Swimming CSS -->
      <div class="sb-bench-panel">
        <div class="sb-bench-panel__top">
          <div class="sb-bench-panel__sport">
            <Waves
              :size="16"
              class="sb-bench-panel__icon sb-bench-panel__icon--swim"
              aria-hidden="true"
            />
            <span class="sb-bench-panel__name">Swimming CSS</span>
            <TermInfoPopover term-id="css" />
          </div>
          <span class="font-telemetry sb-bench-panel__kpi">
            {{ formatSwimPace(benchmarks.swimming.critical_swim_speed_sec_per_100m) }}
          </span>
        </div>

        <dl class="sb-bench-list">
          <div class="sb-bench-list__row">
            <dt class="sb-bench-list__label">400m TT</dt>
            <dd class="font-telemetry sb-bench-list__val">
              {{ formatDuration(benchmarks.swimming.projected_400m_sec) }}
            </dd>
          </div>
          <div class="sb-bench-list__row">
            <dt class="sb-bench-list__label">1500m Olympic</dt>
            <dd class="font-telemetry sb-bench-list__val">
              {{ formatDuration(benchmarks.swimming.projected_1500m_sec) }}
            </dd>
          </div>
          <div class="sb-bench-list__row">
            <dt class="sb-bench-list__label">1900m 70.3</dt>
            <dd class="font-telemetry sb-bench-list__val">
              {{ formatDuration(benchmarks.swimming.projected_1900m_sec) }}
            </dd>
          </div>
        </dl>
      </div>

      <!-- Aerobic & Recovery Stability -->
      <div class="sb-bench-panel">
        <div class="sb-bench-panel__top">
          <div class="sb-bench-panel__sport">
            <Activity
              :size="16"
              class="sb-bench-panel__icon sb-bench-panel__icon--health"
              aria-hidden="true"
            />
            <span class="sb-bench-panel__name">Aerobic Health</span>
          </div>
          <span class="font-telemetry sb-bench-panel__kpi">
            <span>VO2 {{ benchmarks.general_health.vo2_max_latest?.toFixed(1) ?? '—' }}</span>
            <TermInfoPopover term-id="vo2-max" />
          </span>
        </div>

        <dl class="sb-bench-list">
          <div class="sb-bench-list__row">
            <dt class="sb-bench-list__label">VO2 Max Trend</dt>
            <dd class="font-telemetry sb-bench-list__val">
              {{ vo2DeltaText ?? '—' }}
            </dd>
          </div>
          <div class="sb-bench-list__row">
            <dt class="sb-bench-list__label">
              <span>Zone 2 / Week</span>
              <TermInfoPopover term-id="hr-zones" />
            </dt>
            <dd class="font-telemetry sb-bench-list__val">
              {{
                benchmarks.general_health.zone2_weekly_minutes !== null
                  ? `${Math.round(benchmarks.general_health.zone2_weekly_minutes)} min`
                  : '—'
              }}
            </dd>
          </div>
          <div class="sb-bench-list__row">
            <dt class="sb-bench-list__label">
              <span>HRV Stability</span>
              <TermInfoPopover term-id="hrv" />
            </dt>
            <dd class="font-telemetry sb-bench-list__val">
              {{ hrvStabilityPct }}
            </dd>
          </div>
        </dl>
      </div>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-bench-strip__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
}

.sb-bench-strip__eyebrow {
  margin: 0 0 var(--space-0-5);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-bench-strip__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h2);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-bench-strip__grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

@media (min-width: 768px) {
  .sb-bench-strip__grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (min-width: 1280px) {
  .sb-bench-strip__grid {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
}

.sb-bench-panel {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
}

.sb-bench-panel__top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-1) var(--space-2);
  padding-bottom: var(--space-2);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-bench-panel__sport {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
}

.sb-bench-panel__icon--run {
  color: var(--series-run);
}

.sb-bench-panel__icon--bike {
  color: var(--series-bike);
}

.sb-bench-panel__icon--swim {
  color: var(--series-swim);
}

.sb-bench-panel__icon--health {
  color: var(--series-hrv);
}

.sb-bench-panel__name {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-bench-panel__kpi {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
  white-space: nowrap;
}

.sb-bench-panel__subkpi {
  font-size: var(--text-caption);
  font-weight: 500;
  color: var(--text-muted);
  white-space: nowrap;
}

.sb-bench-list {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  margin: 0;
}

.sb-bench-list__row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-bench-list__label {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-bench-list__val {
  display: inline-flex;
  align-items: baseline;
  gap: var(--space-2);
  margin: 0;
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-bench-list__sub {
  font-weight: 400;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-power-curve {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--space-2);
}

.sb-power-curve__chip {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--space-2);
  border-radius: var(--radius-sm);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-hairline);
}

.sb-power-curve__dur {
  font-size: var(--text-label-caps);
  font-weight: 600;
  color: var(--text-muted);
}

.sb-power-curve__watts {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-power-curve__wkg {
  font-size: 0.6875rem;
  color: var(--text-secondary);
}

.sb-bench-empty {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

@media (pointer: coarse) {
  .sb-bench-list {
    gap: var(--space-3-5);
  }
}
</style>
