<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import { ChevronRight, Target } from 'lucide-vue-next';
import { BaseBadge, BaseCard, BaseEmptyState } from '@/components/ui';
import { formatDuration, todayIsoDate } from '@/lib/format';
import type { PlanBenchmarksResponse, PlanSummary } from '../types';

interface Props {
  plans: readonly PlanSummary[];
  primaryBenchmarks?: PlanBenchmarksResponse | null | undefined;
  anchorDate?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  primaryBenchmarks: null,
  anchorDate: () => todayIsoDate(),
});

const orderedPlans = computed<readonly PlanSummary[]>(() =>
  [...props.plans].sort((a, b) => {
    if (a.priority === b.priority) return a.title.localeCompare(b.title);
    return a.priority === 'primary' ? -1 : 1;
  }),
);

function daysRemaining(targetDate: string | null): string {
  if (!targetDate) return 'Ongoing';
  const start = new Date(`${props.anchorDate}T12:00:00Z`).getTime();
  const end = new Date(`${targetDate}T12:00:00Z`).getTime();
  const diffDays = Math.ceil((end - start) / 86_400_000);
  if (diffDays <= 0) return 'Target reached';
  return `${diffDays}d left`;
}

function sportLabel(sport: PlanSummary['sports'][number]): string {
  const labels: Record<PlanSummary['sports'][number], string> = {
    running: 'Run',
    cycling: 'Bike',
    swimming: 'Swim',
    triathlon: 'Tri',
    strength: 'Strength',
    other: 'Other',
  };
  return labels[sport];
}

const primaryProjectionText = computed<string | null>(() => {
  const bench = props.primaryBenchmarks;
  if (!bench || bench.current_projection === null) return null;
  if (bench.goal_metric?.metric_type === 'race_time_sec') {
    const label = bench.goal_metric.distance_label ?? 'Race';
    return `${label} ${formatDuration(bench.current_projection)}`;
  }
  const unit = bench.goal_metric?.unit ?? '';
  return `Est. ${bench.current_projection} ${unit}`.trim();
});
</script>

<template>
  <BaseCard class="sb-plans-card">
    <template #header>
      <div class="sb-plans-card__header">
        <div>
          <span class="sb-plans-card__eyebrow">Parallel Plans</span>
          <h2 class="sb-plans-card__title">Active Plan Progress</h2>
        </div>

        <RouterLink to="/plans" class="sb-plans-card__link">
          <span>Manage</span>
          <ChevronRight :size="14" aria-hidden="true" />
        </RouterLink>
      </div>
    </template>

    <BaseEmptyState
      v-if="orderedPlans.length === 0"
      title="No active plans"
      description="Create a date-bound goal or an ongoing training track to balance load."
    />

    <ul v-else class="sb-plans-list">
      <li
        v-for="plan in orderedPlans"
        :key="plan.plan_id"
        :class="['sb-plan-row', { 'sb-plan-row--primary': plan.priority === 'primary' }]"
      >
        <div class="sb-plan-row__top">
          <div class="sb-plan-row__badges">
            <BaseBadge :tone="plan.priority === 'primary' ? 'primary-plan' : 'supporting-plan'" dot>
              {{ plan.priority === 'primary' ? 'Primary' : 'Supporting' }}
            </BaseBadge>

            <span v-for="sport in plan.sports" :key="sport" class="sb-plan-row__sport">
              {{ sportLabel(sport) }}
            </span>
          </div>

          <span class="font-telemetry sb-plan-row__countdown">
            {{ daysRemaining(plan.target_date) }}
          </span>
        </div>

        <div class="sb-plan-row__title-wrap">
          <h3 class="sb-plan-row__title">{{ plan.title }}</h3>
          <span v-if="plan.current_phase" class="sb-plan-row__phase">{{ plan.current_phase }}</span>
        </div>

        <div class="sb-plan-row__bar-wrap">
          <div
            class="sb-plan-row__track"
            role="progressbar"
            :aria-valuenow="Math.round(plan.progress_pct)"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-label="`${plan.title} completion`"
          >
            <div
              :class="[
                'sb-plan-row__fill',
                plan.priority === 'primary'
                  ? 'sb-plan-row__fill--primary'
                  : 'sb-plan-row__fill--supporting',
              ]"
              :style="{ width: `${Math.min(100, Math.max(0, plan.progress_pct))}%` }"
            />
          </div>
          <span class="font-telemetry sb-plan-row__pct">
            {{ Math.round(plan.progress_pct) }}%
          </span>
        </div>

        <div class="sb-plan-row__meta">
          <span class="font-telemetry">Adherence {{ Math.round(plan.adherence_pct) }}%</span>
          <span v-if="plan.weekly_target_hours !== null" class="font-telemetry">
            {{ plan.weekly_target_hours.toFixed(1) }}h/wk target
          </span>
          <span
            v-if="plan.priority === 'primary' && primaryProjectionText"
            class="sb-plan-row__projection"
          >
            <Target :size="12" aria-hidden="true" />
            <span class="font-telemetry">{{ primaryProjectionText }}</span>
          </span>
        </div>
      </li>
    </ul>
  </BaseCard>
</template>

<style scoped>
.sb-plans-card__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-3);
}

.sb-plans-card__eyebrow {
  display: block;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-plans-card__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  margin-top: 2px;
}

.sb-plans-card__link {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--brand-primary);
  text-decoration: none;
}

.sb-plans-card__link:hover {
  color: var(--brand-hover);
  text-decoration: underline;
}

.sb-plans-list {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  margin: 0;
  padding: 0;
  list-style: none;
}

.sb-plan-row {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding: var(--space-3);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
}

.sb-plan-row--primary {
  background-color: var(--bg-surface);
  border-left: 3px solid var(--brand-primary);
}

.sb-plan-row__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-plan-row__badges {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1-5);
}

.sb-plan-row__sport {
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--text-secondary);
}

.sb-plan-row__countdown {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-secondary);
}

.sb-plan-row__title-wrap {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.sb-plan-row__title {
  font-family: var(--font-display);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-plan-row__phase {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-plan-row__bar-wrap {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-plan-row__track {
  flex: 1;
  height: 6px;
  border-radius: var(--radius-pill);
  background-color: var(--bg-muted);
  overflow: hidden;
}

.sb-plan-row__fill {
  height: 100%;
  border-radius: var(--radius-pill);
}

.sb-plan-row__fill--primary {
  background-color: var(--brand-primary);
}

.sb-plan-row__fill--supporting {
  background-color: var(--series-bike);
}

.sb-plan-row__pct {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
  min-width: 34px;
  text-align: right;
}

.sb-plan-row__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-plan-row__projection {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--brand-text);
  font-weight: 600;
}
</style>
