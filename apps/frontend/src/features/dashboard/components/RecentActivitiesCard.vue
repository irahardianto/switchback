<script setup lang="ts">
import { RouterLink } from 'vue-router';
import { ChevronRight } from 'lucide-vue-next';
import { BaseBadge, BaseCard, BaseEmptyState } from '@/components/ui';
import {
  formatBpm,
  formatDistance,
  formatDuration,
  formatPace,
  formatShortDate,
  formatWatts,
} from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import type { ActivitySummary, DashboardSport } from '../types';

interface Props {
  activities: readonly ActivitySummary[];
  units?: UnitSystem | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
});

function sportLabel(sport: DashboardSport): string {
  const labels: Record<DashboardSport, string> = {
    running: 'Run',
    cycling: 'Bike',
    swimming: 'Swim',
    triathlon: 'Tri',
    strength: 'Strength',
    other: 'Other',
  };
  return labels[sport];
}

function primaryOutput(activity: ActivitySummary): string {
  if (activity.avg_pace_sec_per_km !== null) {
    return formatPace(activity.avg_pace_sec_per_km, props.units);
  }
  if (activity.avg_power_watts !== null) {
    return formatWatts(activity.avg_power_watts);
  }
  return formatBpm(activity.avg_hr_bpm);
}
</script>

<template>
  <BaseCard padding="none" class="sb-recent-card">
    <template #header>
      <div class="sb-recent-card__header">
        <div>
          <span class="sb-recent-card__eyebrow">Completed Sessions</span>
          <h2 class="sb-recent-card__title">Recent Activities</h2>
        </div>

        <RouterLink to="/activities" class="sb-recent-card__link">
          <span>View all activities</span>
          <ChevronRight :size="14" aria-hidden="true" />
        </RouterLink>
      </div>
    </template>

    <div v-if="activities.length === 0" class="sb-recent-card__empty">
      <BaseEmptyState
        title="No activities synced yet"
        description="Run a manual sync or upload a FIT file in Activities to populate your training log."
      />
    </div>

    <template v-else>
      <div class="sb-recent-table-wrap">
        <table class="sb-recent-table">
          <thead>
            <tr>
              <th scope="col">Sport</th>
              <th scope="col">Activity</th>
              <th scope="col">Date</th>
              <th scope="col" class="num">Duration</th>
              <th scope="col" class="num">Distance</th>
              <th scope="col" class="num">Output</th>
              <th scope="col" class="num">Load</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="item in activities" :key="item.activity_id">
              <td>
                <span class="sb-sport-pill">
                  <span
                    :class="['sb-sport-dot', `sb-sport-dot--${item.sport}`]"
                    aria-hidden="true"
                  />
                  {{ sportLabel(item.sport) }}
                </span>
              </td>
              <td>
                <RouterLink :to="`/activities/${item.activity_id}`" class="sb-recent-table__link">
                  {{ item.name }}
                </RouterLink>
                <BaseBadge v-if="item.matched_plan_id" tone="brand" class="sb-recent-table__match">
                  Matched
                </BaseBadge>
              </td>
              <td class="font-telemetry sb-recent-table__muted">
                {{ formatShortDate(item.local_date) }}
              </td>
              <td class="font-telemetry num">{{ formatDuration(item.duration_sec) }}</td>
              <td class="font-telemetry num">{{ formatDistance(item.distance_m, units) }}</td>
              <td class="font-telemetry num">{{ primaryOutput(item) }}</td>
              <td class="font-telemetry num sb-recent-table__load">
                {{ item.training_load !== null ? `${Math.round(item.training_load)}` : '—' }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <ul class="sb-recent-mobile">
        <li v-for="item in activities" :key="item.activity_id" class="sb-recent-mobile__item">
          <div class="sb-recent-mobile__top">
            <span class="sb-sport-pill">
              <span :class="['sb-sport-dot', `sb-sport-dot--${item.sport}`]" aria-hidden="true" />
              {{ sportLabel(item.sport) }}
            </span>
            <span class="font-telemetry sb-recent-mobile__date">
              {{ formatShortDate(item.local_date) }}
            </span>
          </div>

          <RouterLink :to="`/activities/${item.activity_id}`" class="sb-recent-table__link">
            {{ item.name }}
          </RouterLink>

          <div class="font-telemetry sb-recent-mobile__stats">
            <span>{{ formatDuration(item.duration_sec) }}</span>
            <span>{{ formatDistance(item.distance_m, units) }}</span>
            <span>
              {{ item.training_load !== null ? `${Math.round(item.training_load)} TSS` : '—' }}
            </span>
          </div>
        </li>
      </ul>
    </template>
  </BaseCard>
</template>

<style scoped>
.sb-recent-card__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: var(--space-3);
  padding: var(--space-5);
}

@media (min-width: 768px) {
  .sb-recent-card__header {
    padding: var(--space-5) var(--space-6);
  }
}

.sb-recent-card__eyebrow {
  display: block;
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-recent-card__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  margin-top: 2px;
}

.sb-recent-card__link {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--brand-primary);
  text-decoration: none;
}

.sb-recent-card__link:hover {
  color: var(--brand-hover);
  text-decoration: underline;
}

.sb-recent-card__empty {
  padding: var(--space-5);
}

.sb-recent-table-wrap {
  display: none;
  overflow-x: auto;
}

@media (min-width: 768px) {
  .sb-recent-table-wrap {
    display: block;
  }
}

.sb-recent-table {
  width: 100%;
  border-collapse: collapse;
}

.sb-recent-table th,
.sb-recent-table td {
  padding: var(--space-3) var(--space-5);
  border-bottom: 1px solid var(--border-hairline);
  text-align: left;
  font-size: var(--text-body-sm);
  color: var(--text-primary);
}

.sb-recent-table th {
  background-color: var(--bg-subtle);
  font-size: var(--text-label-caps);
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--text-secondary);
}

.sb-recent-table th.num,
.sb-recent-table td.num {
  text-align: right;
  font-size: var(--text-mono-table);
}

.sb-recent-table tbody tr:last-child td {
  border-bottom: 0;
}

.sb-recent-table tbody tr:hover {
  background-color: var(--bg-hover);
}

.sb-recent-table__link {
  font-weight: 600;
  color: var(--text-primary);
  text-decoration: none;
}

.sb-recent-table__link:hover {
  color: var(--brand-primary);
  text-decoration: underline;
}

.sb-recent-table__match {
  margin-left: var(--space-2);
}

.sb-recent-table__muted {
  color: var(--text-secondary);
  font-size: var(--text-mono-table);
}

.sb-recent-table__load {
  font-weight: 600;
}

.sb-sport-pill {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--text-secondary);
}

.sb-sport-dot {
  width: 7px;
  height: 7px;
  border-radius: var(--radius-pill);
  flex-shrink: 0;
}

.sb-sport-dot--running {
  background-color: var(--series-run);
}
.sb-sport-dot--cycling {
  background-color: var(--series-bike);
}
.sb-sport-dot--swimming {
  background-color: var(--series-swim);
}
.sb-sport-dot--strength {
  background-color: var(--series-strength);
}
.sb-sport-dot--triathlon,
.sb-sport-dot--other {
  background-color: var(--series-other);
}

.sb-recent-mobile {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
}

@media (min-width: 768px) {
  .sb-recent-mobile {
    display: none;
  }
}

.sb-recent-mobile__item {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
  padding: var(--space-3-5) var(--space-5);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-recent-mobile__item:last-child {
  border-bottom: 0;
}

.sb-recent-mobile__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.sb-recent-mobile__date,
.sb-recent-mobile__stats {
  font-size: var(--text-mono-table);
  color: var(--text-secondary);
}

.sb-recent-mobile__stats {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
}
</style>
