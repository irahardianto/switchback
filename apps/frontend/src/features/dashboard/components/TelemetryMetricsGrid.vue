<script setup lang="ts">
import { computed } from 'vue';
import type { MetricToggles } from '@/features/auth';
import type {
  DailyWellnessItem,
  ReadinessOverview,
  ReadinessTrendPoint,
} from '@/features/readiness';
import { BaseCard, MetricValue, SparklineSvg } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import type { UnitSystem } from '@/lib/format';
import { buildTelemetryCards } from './telemetryMetricCards';
import type { TelemetryCardItem } from './telemetryMetricCards';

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

const visibleCards = computed<readonly TelemetryCardItem[]>(() =>
  buildTelemetryCards({
    readiness: props.readiness,
    trendPoints: props.trendPoints,
    wellnessItems: props.wellnessItems,
    metricToggles: props.metricToggles,
    units: props.units,
  }),
);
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
