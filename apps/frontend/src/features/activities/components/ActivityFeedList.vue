<script setup lang="ts">
import { ArrowDown, ArrowUp, ArrowUpDown, CheckCircle2, FileCheck2 } from 'lucide-vue-next';
import { BaseBadge, BaseCard } from '@/components/ui';
import { formatBpm, formatDuration, formatShortDate } from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import type { ActivitySortField, ActivitySummary, SortDirection } from '../types';
import {
  formatActivityIntensityMetric,
  formatActivityVolumeOrDistance,
  formatSubSport,
  getSportMeta,
} from './sportMeta';

interface Props {
  activities: readonly ActivitySummary[];
  sortBy: ActivitySortField;
  sortDir: SortDirection;
  units?: UnitSystem | undefined;
  timeZone?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
  timeZone: undefined,
});

const emit = defineEmits<{
  sort: [field: ActivitySortField];
}>();

function ariaSortFor(field: ActivitySortField): 'ascending' | 'descending' | 'none' {
  if (props.sortBy !== field) {
    return 'none';
  }
  return props.sortDir === 'asc' ? 'ascending' : 'descending';
}

function formatLoad(load: number | null): string {
  if (load === null || !Number.isFinite(load)) {
    return '—';
  }
  return load.toFixed(0);
}
</script>

<template>
  <div class="sb-act-feed">
    <!-- Desktop hairline table -->
    <BaseCard padding="none" class="sb-act-feed__desktop">
      <div class="sb-table-wrap">
        <table class="sb-act-table">
          <thead>
            <tr>
              <th scope="col" class="sb-act-table__th">Sport</th>
              <th scope="col" class="sb-act-table__th">Activity</th>
              <th
                scope="col"
                class="sb-act-table__th sb-act-table__th--num"
                :aria-sort="ariaSortFor('start_time')"
              >
                <button
                  type="button"
                  class="sb-sort-btn sb-sort-btn--num"
                  @click="emit('sort', 'start_time')"
                >
                  <span>Date</span>
                  <ArrowUp
                    v-if="sortBy === 'start_time' && sortDir === 'asc'"
                    :size="12"
                    aria-hidden="true"
                  />
                  <ArrowDown v-else-if="sortBy === 'start_time'" :size="12" aria-hidden="true" />
                  <ArrowUpDown v-else :size="12" class="sb-sort-btn__idle" aria-hidden="true" />
                </button>
              </th>
              <th
                scope="col"
                class="sb-act-table__th sb-act-table__th--num"
                :aria-sort="ariaSortFor('duration_sec')"
              >
                <button
                  type="button"
                  class="sb-sort-btn sb-sort-btn--num"
                  @click="emit('sort', 'duration_sec')"
                >
                  <span>Duration</span>
                  <ArrowUp
                    v-if="sortBy === 'duration_sec' && sortDir === 'asc'"
                    :size="12"
                    aria-hidden="true"
                  />
                  <ArrowDown v-else-if="sortBy === 'duration_sec'" :size="12" aria-hidden="true" />
                  <ArrowUpDown v-else :size="12" class="sb-sort-btn__idle" aria-hidden="true" />
                </button>
              </th>
              <th
                scope="col"
                class="sb-act-table__th sb-act-table__th--num"
                :aria-sort="ariaSortFor('distance_m')"
              >
                <button
                  type="button"
                  class="sb-sort-btn sb-sort-btn--num"
                  @click="emit('sort', 'distance_m')"
                >
                  <span>Dist / Vol</span>
                  <ArrowUp
                    v-if="sortBy === 'distance_m' && sortDir === 'asc'"
                    :size="12"
                    aria-hidden="true"
                  />
                  <ArrowDown v-else-if="sortBy === 'distance_m'" :size="12" aria-hidden="true" />
                  <ArrowUpDown v-else :size="12" class="sb-sort-btn__idle" aria-hidden="true" />
                </button>
              </th>
              <th scope="col" class="sb-act-table__th sb-act-table__th--num">Pace / Power</th>
              <th scope="col" class="sb-act-table__th sb-act-table__th--num">Avg HR</th>
              <th
                scope="col"
                class="sb-act-table__th sb-act-table__th--num"
                :aria-sort="ariaSortFor('training_load')"
              >
                <button
                  type="button"
                  class="sb-sort-btn sb-sort-btn--num"
                  @click="emit('sort', 'training_load')"
                >
                  <span>Load</span>
                  <ArrowUp
                    v-if="sortBy === 'training_load' && sortDir === 'asc'"
                    :size="12"
                    aria-hidden="true"
                  />
                  <ArrowDown v-else-if="sortBy === 'training_load'" :size="12" aria-hidden="true" />
                  <ArrowUpDown v-else :size="12" class="sb-sort-btn__idle" aria-hidden="true" />
                </button>
              </th>
              <th scope="col" class="sb-act-table__th">Plan &amp; FIT</th>
            </tr>
          </thead>

          <tbody>
            <tr v-for="activity in activities" :key="activity.activity_id" class="sb-act-row">
              <td class="sb-act-row__cell">
                <BaseBadge :tone="getSportMeta(activity.sport).badgeTone" dot>
                  {{ getSportMeta(activity.sport).shortLabel }}
                </BaseBadge>
              </td>
              <td class="sb-act-row__cell sb-act-row__title-cell">
                <RouterLink :to="`/activities/${activity.activity_id}`" class="sb-act-row__link">
                  <span class="sb-act-row__name">{{ activity.name }}</span>
                  <span v-if="activity.sub_sport" class="sb-act-row__sub">
                    {{ formatSubSport(activity.sub_sport) }}
                  </span>
                </RouterLink>
              </td>
              <td class="sb-act-row__cell sb-act-row__num font-telemetry">
                {{ formatShortDate(activity.local_date, timeZone) }}
              </td>
              <td class="sb-act-row__cell sb-act-row__num font-telemetry">
                {{ formatDuration(activity.duration_sec) }}
              </td>
              <td class="sb-act-row__cell sb-act-row__num font-telemetry">
                {{ formatActivityVolumeOrDistance(activity, units) }}
              </td>
              <td class="sb-act-row__cell sb-act-row__num font-telemetry">
                {{ formatActivityIntensityMetric(activity, units) }}
              </td>
              <td class="sb-act-row__cell sb-act-row__num font-telemetry">
                {{ formatBpm(activity.avg_hr_bpm) }}
              </td>
              <td class="sb-act-row__cell sb-act-row__num font-telemetry sb-act-row__load">
                {{ formatLoad(activity.training_load) }}
              </td>
              <td class="sb-act-row__cell">
                <div class="sb-act-row__badges">
                  <BaseBadge v-if="activity.matched_plan_id" tone="ready">
                    <CheckCircle2 :size="11" aria-hidden="true" />
                    <span>Matched</span>
                  </BaseBadge>
                  <BaseBadge v-else tone="neutral">Ad-hoc</BaseBadge>

                  <span
                    v-if="activity.has_streams || activity.source === 'fit_upload'"
                    class="sb-fit-pill font-telemetry"
                    title="High-resolution FIT telemetry parsed"
                  >
                    <FileCheck2 :size="12" aria-hidden="true" />
                    <span>FIT</span>
                  </span>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </BaseCard>

    <!-- Mobile stacked cards (< 768px) -->
    <div class="sb-act-feed__mobile">
      <RouterLink
        v-for="activity in activities"
        :key="activity.activity_id"
        :to="`/activities/${activity.activity_id}`"
        class="sb-act-mcard"
      >
        <div class="sb-act-mcard__top">
          <div class="sb-act-mcard__sport-row">
            <BaseBadge :tone="getSportMeta(activity.sport).badgeTone" dot>
              {{ getSportMeta(activity.sport).shortLabel }}
            </BaseBadge>
            <span
              v-if="activity.has_streams || activity.source === 'fit_upload'"
              class="sb-fit-pill font-telemetry"
            >
              <FileCheck2 :size="12" aria-hidden="true" />
              <span>FIT</span>
            </span>
          </div>
          <span class="sb-act-mcard__date font-telemetry">
            {{ formatShortDate(activity.local_date, timeZone) }}
          </span>
        </div>

        <h3 class="sb-act-mcard__title">{{ activity.name }}</h3>

        <div class="sb-act-mcard__metrics font-telemetry">
          <div class="sb-act-mcard__metric">
            <span class="sb-act-mcard__metric-label">Time</span>
            <span>{{ formatDuration(activity.duration_sec) }}</span>
          </div>
          <div class="sb-act-mcard__metric">
            <span class="sb-act-mcard__metric-label">Dist / Vol</span>
            <span>{{ formatActivityVolumeOrDistance(activity, units) }}</span>
          </div>
          <div class="sb-act-mcard__metric">
            <span class="sb-act-mcard__metric-label">Intensity</span>
            <span>{{ formatActivityIntensityMetric(activity, units) }}</span>
          </div>
          <div class="sb-act-mcard__metric">
            <span class="sb-act-mcard__metric-label">Load</span>
            <span>{{ formatLoad(activity.training_load) }}</span>
          </div>
        </div>

        <div class="sb-act-mcard__footer">
          <BaseBadge v-if="activity.matched_plan_id" tone="ready">
            <CheckCircle2 :size="11" aria-hidden="true" />
            <span>Matched to Plan</span>
          </BaseBadge>
          <BaseBadge v-else tone="neutral">Ad-hoc Session</BaseBadge>
          <span v-if="activity.avg_hr_bpm !== null" class="sb-act-mcard__hr font-telemetry">
            {{ formatBpm(activity.avg_hr_bpm) }}
          </span>
        </div>
      </RouterLink>
    </div>
  </div>
</template>

<style scoped>
.sb-act-feed__desktop {
  display: none;
}

.sb-act-feed__mobile {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-table-wrap {
  width: 100%;
  overflow-x: auto;
}

.sb-act-table {
  width: 100%;
  border-collapse: collapse;
  text-align: left;
}

.sb-act-table__th {
  padding: var(--space-3) var(--space-4);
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

.sb-act-table__th--num {
  text-align: right;
}

.sb-sort-btn {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  border: 0;
  padding: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  letter-spacing: inherit;
  text-transform: inherit;
  cursor: pointer;
}

.sb-sort-btn--num {
  justify-content: flex-end;
  width: 100%;
}

.sb-sort-btn:hover {
  color: var(--text-primary);
}

.sb-sort-btn__idle {
  opacity: 0.5;
}

.sb-act-row {
  transition: background-color var(--duration-fast) var(--ease-standard);
}

.sb-act-row:hover {
  background-color: var(--bg-hover);
}

.sb-act-row__cell {
  padding: var(--space-3-5) var(--space-4);
  border-bottom: 1px solid var(--border-hairline);
  font-size: var(--text-body-sm);
  color: var(--text-primary);
  vertical-align: middle;
  white-space: nowrap;
}

.sb-act-row:last-child .sb-act-row__cell {
  border-bottom: 0;
}

.sb-act-row__title-cell {
  white-space: normal;
  min-width: 210px;
}

.sb-act-row__link {
  display: flex;
  flex-direction: column;
  gap: 2px;
  color: inherit;
  text-decoration: none;
}

.sb-act-row__link:hover .sb-act-row__name {
  color: var(--brand-primary);
}

.sb-act-row__name {
  font-weight: 600;
  color: var(--text-primary);
  transition: color var(--duration-fast) var(--ease-standard);
}

.sb-act-row__sub {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-act-row__num {
  text-align: right;
  font-size: var(--text-mono-table);
  color: var(--text-primary);
}

.sb-act-row__load {
  font-weight: 600;
}

.sb-act-row__badges {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
}

.sb-fit-pill {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  height: 22px;
  padding: 0 7px;
  border-radius: var(--radius-xs);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: 0.6875rem;
  font-weight: 600;
}

/* Mobile Card */
.sb-act-mcard {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-xs);
  text-decoration: none;
  color: var(--text-primary);
  transition: var(--transition-interactive);
}

.sb-act-mcard:hover {
  border-color: var(--border-strong);
  box-shadow: var(--shadow-sm);
}

.sb-act-mcard__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-act-mcard__sport-row {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
}

.sb-act-mcard__date {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-act-mcard__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  line-height: 1.3;
  color: var(--text-primary);
}

.sb-act-mcard__metrics {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-2-5);
  padding: var(--space-2-5) var(--space-3);
  background-color: var(--bg-subtle);
  border-radius: var(--radius-md);
  font-size: var(--text-mono-table);
}

.sb-act-mcard__metric {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.sb-act-mcard__metric-label {
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-act-mcard__footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-act-mcard__hr {
  font-size: var(--text-caption);
  color: var(--text-secondary);
}

@media (min-width: 768px) {
  .sb-act-feed__desktop {
    display: flex;
  }

  .sb-act-feed__mobile {
    display: none;
  }
}
</style>
