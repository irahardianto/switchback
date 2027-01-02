<script setup lang="ts">
import { computed, ref } from 'vue';
import { ArrowDown, ArrowUp } from 'lucide-vue-next';
import { BaseBadge, BaseCard } from '@/components/ui';
import { formatShortDate } from '@/lib/format';
import type { UnitSystem } from '@/lib/format';
import { buildAnnualTableRows, sortAnnualRows } from '../comparisonsModel';
import type { AnnualSortColumn, TrainingComparisonsResponse } from '../comparisonsTypes';

interface Props {
  report: TrainingComparisonsResponse;
  units?: UnitSystem | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  units: 'metric',
});

const sortBy = ref<AnnualSortColumn>('year');
const sortDir = ref<'asc' | 'desc'>('desc');

const columns: readonly { key: AnnualSortColumn; label: string; align: 'left' | 'right' }[] = [
  { key: 'year', label: 'Year', align: 'left' },
  { key: 'sessions', label: 'Activities', align: 'right' },
  { key: 'hours', label: 'Hours', align: 'right' },
  { key: 'distance', label: 'Distance', align: 'right' },
  { key: 'elevation', label: 'Elevation', align: 'right' },
  { key: 'tss', label: 'Total TSS', align: 'right' },
  { key: 'avg_ctl', label: 'Avg CTL', align: 'right' },
  { key: 'avg_hrv', label: 'Avg HRV', align: 'right' },
];

const rows = computed(() =>
  sortAnnualRows(buildAnnualTableRows(props.report, props.units), sortBy.value, sortDir.value),
);

const ytdFootnote = computed(() => {
  const currentYear = props.report.as_of_date.slice(0, 4);
  const startLabel = formatShortDate(`${currentYear}-01-01`);
  const endLabel = formatShortDate(props.report.as_of_date);
  return `${currentYear} reflects ${startLabel} – ${endLabel} (YTD). Charts above compare matching calendar-day YTD windows.`;
});

function toggleSort(column: AnnualSortColumn): void {
  if (sortBy.value === column) {
    sortDir.value = sortDir.value === 'desc' ? 'asc' : 'desc';
    return;
  }
  sortBy.value = column;
  sortDir.value = 'desc';
}

function getAriaSort(column: AnnualSortColumn): 'ascending' | 'descending' | 'none' {
  if (sortBy.value !== column) return 'none';
  return sortDir.value === 'asc' ? 'ascending' : 'descending';
}
</script>

<template>
  <BaseCard padding="none" class="sb-annual-card">
    <template #header>
      <div class="sb-annual-card__header">
        <div>
          <h2 class="sb-annual-card__title">Annual &amp; Benchmark Summary</h2>
          <p class="sb-annual-card__note">{{ ytdFootnote }}</p>
        </div>
      </div>
    </template>

    <!-- Desktop 9-column sortable table -->
    <div class="sb-annual-table-wrap">
      <table class="sb-annual-table">
        <thead>
          <tr>
            <th
              v-for="col in columns"
              :key="col.key"
              scope="col"
              :aria-sort="getAriaSort(col.key)"
              :class="{ num: col.align === 'right' }"
            >
              <button type="button" class="sb-annual-sort-btn" @click="toggleSort(col.key)">
                <span>{{ col.label }}</span>
                <ArrowUp
                  v-if="sortBy === col.key && sortDir === 'asc'"
                  :size="12"
                  aria-hidden="true"
                />
                <ArrowDown
                  v-else-if="sortBy === col.key && sortDir === 'desc'"
                  :size="12"
                  aria-hidden="true"
                />
              </button>
            </th>
            <th scope="col" class="num">Best VDOT / FTP / CSS</th>
          </tr>
        </thead>
        <tbody class="font-telemetry">
          <tr v-for="row in rows" :key="row.year">
            <td>
              <div class="sb-annual-year-cell">
                <span>{{ row.label }}</span>
                <BaseBadge v-if="row.isYtd" tone="neutral">YTD</BaseBadge>
              </div>
            </td>
            <td class="num">{{ row.sessions }}</td>
            <td class="num">{{ row.hoursText }}</td>
            <td class="num">{{ row.distanceText }}</td>
            <td class="num">{{ row.elevationText }}</td>
            <td class="num">{{ row.totalTssText }}</td>
            <td class="num">{{ row.avgCtlText }}</td>
            <td class="num">{{ row.avgHrvText }}</td>
            <td class="num">
              <span aria-hidden="true"
                >{{ row.vdotText }} · {{ row.ftpText }} · {{ row.cssText }}</span
              >
              <span class="sr-only">{{ row.benchmarksSrLabel }}</span>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <!-- Mobile stacked cards (< 768px) -->
    <div class="sb-annual-mcards">
      <article v-for="row in rows" :key="`m-${row.year}`" class="sb-annual-mcard">
        <div class="sb-annual-mcard__hdr">
          <div class="sb-annual-year-cell">
            <span class="sb-annual-mcard__year font-telemetry">{{ row.label }}</span>
            <BaseBadge v-if="row.isYtd" tone="neutral">YTD</BaseBadge>
          </div>
          <BaseBadge tone="brand">
            <span class="font-telemetry">{{ row.sessions }} acts</span>
          </BaseBadge>
        </div>

        <dl class="sb-annual-mcard__grid">
          <div>
            <dt>Hours</dt>
            <dd class="font-telemetry">{{ row.hoursText }}</dd>
          </div>
          <div>
            <dt>Distance</dt>
            <dd class="font-telemetry">{{ row.distanceText }}</dd>
          </div>
          <div>
            <dt>Elevation</dt>
            <dd class="font-telemetry">{{ row.elevationText }}</dd>
          </div>
          <div>
            <dt>Total TSS</dt>
            <dd class="font-telemetry">{{ row.totalTssText }}</dd>
          </div>
          <div>
            <dt>Avg CTL</dt>
            <dd class="font-telemetry">{{ row.avgCtlText }}</dd>
          </div>
          <div>
            <dt>Avg HRV</dt>
            <dd class="font-telemetry">{{ row.avgHrvText }}</dd>
          </div>
        </dl>

        <div class="sb-annual-mcard__footer">
          <span class="sb-annual-mcard__bench-label">Benchmarks</span>
          <span class="font-telemetry sb-annual-mcard__bench-vals" aria-hidden="true">
            VDOT {{ row.vdotText }} · FTP {{ row.ftpText }} · CSS {{ row.cssText }}
          </span>
          <span class="sr-only">{{ row.benchmarksSrLabel }}</span>
        </div>
      </article>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-annual-card__header {
  width: 100%;
}

.sb-annual-card__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-annual-card__note {
  margin: var(--space-1) 0 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-annual-table-wrap {
  display: none;
  overflow-x: auto;
}

.sb-annual-table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--text-mono-table);
}

.sb-annual-table th,
.sb-annual-table td {
  padding: var(--space-2-5) var(--space-4);
  border-bottom: 1px solid var(--border-hairline);
  text-align: left;
  color: var(--text-primary);
  white-space: nowrap;
}

.sb-annual-table th {
  background-color: var(--bg-subtle);
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-secondary);
}

.sb-annual-table th.num,
.sb-annual-table td.num {
  text-align: right;
}

.sb-annual-table tbody tr:last-child td {
  border-bottom: 0;
}

.sb-annual-table tbody tr:hover {
  background-color: var(--bg-hover);
}

.sb-annual-sort-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border: 0;
  padding: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  letter-spacing: inherit;
  text-transform: inherit;
  cursor: pointer;
}

.sb-annual-sort-btn:hover {
  color: var(--brand-primary);
}

.sb-annual-year-cell {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-annual-mcards {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
}

.sb-annual-mcard {
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
  background-color: var(--bg-surface);
  overflow: hidden;
}

.sb-annual-mcard__hdr {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-3);
  border-bottom: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
}

.sb-annual-mcard__year {
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-annual-mcard__grid {
  margin: 0;
  padding: var(--space-3);
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-2-5);
}

.sb-annual-mcard__grid dt {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-annual-mcard__grid dd {
  margin: 2px 0 0;
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-annual-mcard__footer {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--space-2-5) var(--space-3);
  border-top: 1px solid var(--border-hairline);
}

.sb-annual-mcard__bench-label {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-annual-mcard__bench-vals {
  font-size: var(--text-caption);
  color: var(--text-secondary);
}

@media (min-width: 768px) {
  .sb-annual-table-wrap {
    display: block;
  }

  .sb-annual-mcards {
    display: none;
  }
}
</style>
