<script setup lang="ts">
import { ArrowDown, ArrowUp, Minus } from 'lucide-vue-next';
import { BaseCard, MetricValue } from '@/components/ui';
import type { ComparisonCardViewModel } from '../comparisonsModel';

interface Props {
  card: ComparisonCardViewModel;
}

defineProps<Props>();
</script>

<template>
  <BaseCard padding="sm" class="sb-cmp-card">
    <div class="sb-cmp-card__inner">
      <MetricValue
        :label="card.label"
        :value="card.value"
        :unit="card.unit"
        size="metric"
        :baseline-note="card.secondary"
      />

      <ul class="sb-cmp-card__deltas" :aria-label="`${card.label} comparisons`">
        <li
          v-for="row in card.deltas"
          :key="`${row.prefix}-${row.baselineLabel}`"
          class="sb-cmp-card__delta-row"
        >
          <span class="sb-cmp-card__prefix">{{ row.prefix }}</span>

          <span v-if="row.missing" class="sb-cmp-card__missing font-telemetry">
            <Minus :size="12" aria-hidden="true" />
            <span>{{ row.text }}</span>
          </span>

          <template v-else>
            <span
              :class="['sb-cmp-card__pill', 'font-telemetry', `sb-cmp-card__pill--${row.tone}`]"
            >
              <ArrowUp v-if="row.direction === 'up'" :size="12" aria-hidden="true" />
              <ArrowDown v-else-if="row.direction === 'down'" :size="12" aria-hidden="true" />
              <Minus v-else :size="12" aria-hidden="true" />
              <span>{{ row.text }}</span>
            </span>
            <span class="sb-cmp-card__baseline">vs {{ row.baselineLabel }}</span>
          </template>
        </li>
      </ul>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-cmp-card__inner {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  height: 100%;
}

.sb-cmp-card__deltas {
  list-style: none;
  margin: 0;
  padding: var(--space-2-5) 0 0;
  border-top: 1px solid var(--border-hairline);
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-cmp-card__delta-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1-5);
  font-size: var(--text-caption);
  line-height: 1.35;
}

.sb-cmp-card__prefix {
  min-width: 30px;
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-cmp-card__pill {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 2px 6px;
  border-radius: var(--radius-pill);
  font-size: 0.6875rem;
  font-weight: 600;
}

.sb-cmp-card__pill--neutral {
  background-color: var(--bg-muted);
  color: var(--text-secondary);
}

.sb-cmp-card__pill--ready {
  background-color: var(--signal-ready-soft);
  color: var(--signal-ready-text);
}

.sb-cmp-card__pill--caution {
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
}

.sb-cmp-card__pill--rest {
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
}

.sb-cmp-card__baseline {
  color: var(--text-muted);
  font-size: var(--text-caption);
}

.sb-cmp-card__missing {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  color: var(--text-muted);
  font-size: var(--text-caption);
}
</style>
