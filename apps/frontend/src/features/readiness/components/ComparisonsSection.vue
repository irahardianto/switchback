<script setup lang="ts">
import { computed } from 'vue';
import { AlertCircle, RefreshCw } from 'lucide-vue-next';
import { BaseButton, BaseCard, BaseEmptyState, SkeletonLoader } from '@/components/ui';
import type { UnitSystem } from '@/lib/format';
import { buildComparisonCards } from '../comparisonsModel';
import type { TrainingComparisonsResponse } from '../comparisonsTypes';
import AnnualComparisonTable from './AnnualComparisonTable.vue';
import ComparisonMetricCard from './ComparisonMetricCard.vue';
import HistoryUnlockCard from './HistoryUnlockCard.vue';
import YtdComparisonChart from './YtdComparisonChart.vue';

interface Props {
  report: TrainingComparisonsResponse | null;
  loading: boolean;
  error: string | null;
  units?: UnitSystem | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
});

const emit = defineEmits<{
  retry: [];
}>();

const isEmpty = computed(() => {
  if (!props.report) return false;
  return (
    props.report.coverage.total_activities === 0 && props.report.coverage.total_wellness_days === 0
  );
});

const cards = computed(() => (props.report ? buildComparisonCards(props.report, props.units) : []));
</script>

<template>
  <div class="sb-comparisons">
    <template v-if="loading && !report">
      <div class="sb-comparisons__kpi-grid">
        <BaseCard v-for="idx in 6" :key="idx" padding="sm">
          <SkeletonLoader variant="metric" label="Loading comparison metric" />
        </BaseCard>
      </div>
      <BaseCard>
        <SkeletonLoader variant="chart" height="280px" label="Loading multi-year chart" />
      </BaseCard>
      <BaseCard padding="sm">
        <SkeletonLoader variant="table-row" :lines="3" label="Loading annual summary table" />
      </BaseCard>
    </template>

    <BaseCard v-else-if="error && !report" accent="rest">
      <div class="sb-comparisons__error" role="alert">
        <AlertCircle :size="18" class="sb-comparisons__err-icon" aria-hidden="true" />
        <div class="sb-comparisons__err-body">
          <p class="sb-comparisons__err-msg">{{ error }}</p>
          <BaseButton variant="secondary" size="sm" @click="emit('retry')">
            <template #leading>
              <RefreshCw :size="14" aria-hidden="true" />
            </template>
            Retry comparisons
          </BaseButton>
        </div>
      </div>
    </BaseCard>

    <template v-else-if="report">
      <HistoryUnlockCard :coverage="report.coverage" :as-of-date="report.as_of_date" />

      <BaseCard v-if="isEmpty">
        <BaseEmptyState
          title="No historical data yet"
          description="Sync your wearable history in Settings to unlock Month-over-Month momentum, Year-over-Year volume, and benchmark progression."
        >
          <template #action>
            <RouterLink to="/settings#data-sync" class="sb-comparisons__empty-cta">
              Open Data &amp; Sync
            </RouterLink>
          </template>
        </BaseEmptyState>
      </BaseCard>

      <template v-else>
        <div v-if="error" class="sb-comparisons__inline-err" role="alert">
          <AlertCircle :size="16" aria-hidden="true" />
          <span>{{ error }}</span>
          <BaseButton variant="ghost" size="sm" @click="emit('retry')">Retry</BaseButton>
        </div>

        <section
          class="sb-comparisons__kpi-grid"
          aria-label="Month-over-Month and Year-over-Year KPIs"
        >
          <ComparisonMetricCard v-for="card in cards" :key="card.id" :card="card" />
        </section>

        <section aria-label="Multi-year training comparisons chart">
          <YtdComparisonChart :report="report" :units="units" />
        </section>

        <section aria-label="Annual and benchmark summary">
          <AnnualComparisonTable :report="report" :units="units" />
        </section>
      </template>
    </template>
  </div>
</template>

<style scoped>
.sb-comparisons {
  display: flex;
  flex-direction: column;
  gap: var(--space-6);
}

.sb-comparisons__kpi-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-4);
}

@media (min-width: 640px) {
  .sb-comparisons__kpi-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (min-width: 1024px) {
  .sb-comparisons__kpi-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-5);
  }
}

.sb-comparisons__error {
  display: flex;
  align-items: flex-start;
  gap: var(--space-3);
  color: var(--signal-rest-text);
}

.sb-comparisons__err-icon {
  color: var(--signal-rest);
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-comparisons__err-body {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--space-2-5);
}

.sb-comparisons__err-msg {
  margin: 0;
  font-size: var(--text-body-sm);
}

.sb-comparisons__inline-err {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
  font-size: var(--text-body-sm);
}

.sb-comparisons__empty-cta {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 40px;
  padding: 0 var(--space-4);
  border-radius: var(--radius-md);
  background-color: var(--brand-primary);
  color: var(--text-on-brand);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 600;
  text-decoration: none;
  transition: var(--transition-colors);
}

.sb-comparisons__empty-cta:hover {
  background-color: var(--brand-hover);
}
</style>
