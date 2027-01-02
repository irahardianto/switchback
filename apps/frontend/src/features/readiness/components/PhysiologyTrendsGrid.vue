<script setup lang="ts">
import { computed } from 'vue';
import { BaseCard, MetricValue, SparklineSvg } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import type { DailyWellnessItem, ReadinessOverview, ReadinessTrendPoint } from '../types';
import { buildPhysiologyCards } from './physiologyMetrics';
import type { TrendCardModel, VisiblePhysiologyFlags } from './physiologyMetrics';

export type { VisiblePhysiologyFlags } from './physiologyMetrics';

interface Props {
  overview: ReadinessOverview | null;
  trendPoints: readonly ReadinessTrendPoint[];
  wellnessItems: readonly DailyWellnessItem[];
  visibleMetrics?: VisiblePhysiologyFlags | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  visibleMetrics: undefined,
});

const cards = computed<readonly TrendCardModel[]>(() =>
  buildPhysiologyCards({
    overview: props.overview,
    trendPoints: props.trendPoints,
    wellnessItems: props.wellnessItems,
    visibleMetrics: props.visibleMetrics,
  }),
);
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
