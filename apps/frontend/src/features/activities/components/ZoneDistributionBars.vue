<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { BaseCard } from '@/components/ui';
import { TermInfoPopover } from '@/features/glossary';
import { formatDuration } from '@/lib/format';
import { buildHrZoneRows, buildPowerZoneRows } from './sportMeta';
import type { ZoneRowDescriptor } from './sportMeta';

interface Props {
  hrZoneSeconds: readonly number[] | null;
  powerZoneSeconds: readonly number[] | null;
}

const props = defineProps<Props>();

const hrRows = computed(() => buildHrZoneRows(props.hrZoneSeconds));
const powerRows = computed(() => buildPowerZoneRows(props.powerZoneSeconds));

const hasHr = computed(() => hrRows.value.some((row) => row.seconds > 0));
const hasPower = computed(() => powerRows.value.some((row) => row.seconds > 0));

const activeTab = ref<'hr' | 'power'>(hasHr.value ? 'hr' : 'power');

watch(
  [hasHr, hasPower],
  ([hrAvailable, powerAvailable]) => {
    if (activeTab.value === 'hr' && !hrAvailable && powerAvailable) {
      activeTab.value = 'power';
    } else if (activeTab.value === 'power' && !powerAvailable && hrAvailable) {
      activeTab.value = 'hr';
    }
  },
  { immediate: true },
);

const activeRows = computed<readonly ZoneRowDescriptor[]>(() =>
  activeTab.value === 'power' && hasPower.value ? powerRows.value : hrRows.value,
);

const totalZoneSeconds = computed(() =>
  activeRows.value.reduce((acc, row) => acc + row.seconds, 0),
);
</script>

<template>
  <BaseCard>
    <template #header>
      <div class="sb-zones-hdr">
        <div>
          <h2 class="sb-zones-hdr__title">
            <span>Time in Zones</span>
            <TermInfoPopover term-id="hr-zones" />
          </h2>
          <p class="sb-zones-hdr__sub">
            {{
              activeTab === 'power'
                ? '7-zone cycling / running power distribution'
                : '5-zone heart rate distribution'
            }}
          </p>
        </div>

        <div
          v-if="hasHr && hasPower"
          class="sb-zones-tabs"
          role="group"
          aria-label="Zone breakdown type"
        >
          <button
            type="button"
            :aria-pressed="activeTab === 'hr'"
            :class="['sb-zones-tab', { 'sb-zones-tab--active': activeTab === 'hr' }]"
            @click="activeTab = 'hr'"
          >
            HR (5-Zone)
          </button>
          <button
            type="button"
            :aria-pressed="activeTab === 'power'"
            :class="['sb-zones-tab', { 'sb-zones-tab--active': activeTab === 'power' }]"
            @click="activeTab = 'power'"
          >
            Power (7-Zone)
          </button>
        </div>
      </div>
    </template>

    <div v-if="hasHr || hasPower" class="sb-zones-list" role="list">
      <div
        v-for="row in activeRows"
        :key="`${activeTab}-${row.code}`"
        class="sb-zone-row"
        role="listitem"
      >
        <div class="sb-zone-row__label-col">
          <span class="sb-zone-row__code font-telemetry">{{ row.code }}</span>
          <span class="sb-zone-row__name">{{ row.label }}</span>
        </div>

        <div class="sb-zone-row__track" aria-hidden="true">
          <div
            class="sb-zone-row__fill"
            :style="{
              width: `${Math.max(row.percent > 0 ? 2 : 0, Math.min(100, row.percent))}%`,
              backgroundColor: row.colorVar,
            }"
          />
        </div>

        <div class="sb-zone-row__stats font-telemetry">
          <span class="sb-zone-row__time">{{ formatDuration(row.seconds) }}</span>
          <span class="sb-zone-row__pct">{{ row.percent.toFixed(0) }}%</span>
        </div>
      </div>

      <div class="sb-zones-total font-telemetry">
        <span>Total classified time</span>
        <span>{{ formatDuration(totalZoneSeconds) }}</span>
      </div>
    </div>

    <p v-else class="sb-zones-empty">Zone distribution data is not available for this activity.</p>
  </BaseCard>
</template>

<style scoped>
.sb-zones-hdr {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  width: 100%;
}

.sb-zones-hdr__title {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-zones-hdr__sub {
  margin: 2px 0 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-zones-tabs {
  display: inline-flex;
  padding: 2px;
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-zones-tab {
  min-height: 30px;
  padding: 0 var(--space-2-5);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-caption);
  font-weight: 600;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-zones-tab--active {
  background-color: var(--bg-surface);
  color: var(--brand-text);
  box-shadow: var(--shadow-xs);
}

.sb-zones-list {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-zone-row {
  display: grid;
  grid-template-columns: minmax(110px, 145px) 1fr auto;
  align-items: center;
  gap: var(--space-3);
}

.sb-zone-row__label-col {
  display: flex;
  align-items: baseline;
  gap: var(--space-2);
  min-width: 0;
}

.sb-zone-row__code {
  font-size: var(--text-caption);
  font-weight: 700;
  color: var(--text-primary);
  flex-shrink: 0;
}

.sb-zone-row__name {
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-zone-row__track {
  height: 14px;
  width: 100%;
  background-color: var(--bg-muted);
  border-radius: var(--radius-xs);
  overflow: hidden;
}

.sb-zone-row__fill {
  height: 100%;
  border-radius: 0 var(--radius-xs) var(--radius-xs) 0;
}

.sb-zone-row__stats {
  display: inline-flex;
  align-items: baseline;
  justify-content: flex-end;
  gap: var(--space-2-5);
  min-width: 96px;
  font-size: var(--text-mono-table);
}

.sb-zone-row__time {
  color: var(--text-primary);
  font-weight: 600;
}

.sb-zone-row__pct {
  min-width: 34px;
  text-align: right;
  color: var(--text-muted);
}

.sb-zones-total {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-top: var(--space-3);
  border-top: 1px solid var(--border-hairline);
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-zones-empty {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-muted);
}

@media (pointer: coarse) {
  .sb-zones-tab {
    min-height: var(--space-11);
  }
}
</style>
