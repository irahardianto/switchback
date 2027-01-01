<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RotateCcw, Search } from 'lucide-vue-next';
import { BaseButton, BaseInput, BaseSelect } from '@/components/ui';
import type { SelectOption } from '@/components/ui';
import type { ActivityDateRangePreset, ActivitySport } from '../types';
import { SPORT_META_LIST } from './sportMeta';

interface Props {
  sport: ActivitySport | 'all';
  query: string;
  dateRange: ActivityDateRangePreset;
  hasActiveFilters?: boolean | undefined;
  disabled?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  hasActiveFilters: false,
  disabled: false,
});

const emit = defineEmits<{
  'update:sport': [sport: ActivitySport | 'all'];
  'update:query': [query: string];
  'update:dateRange': [range: ActivityDateRangePreset];
  clear: [];
}>();

const searchDraft = ref(props.query);

watch(
  () => props.query,
  (next) => {
    if (next !== searchDraft.value) {
      searchDraft.value = next;
    }
  },
);

const dateRangeOptions: readonly SelectOption[] = [
  { value: 'all', label: 'All dates' },
  { value: '7d', label: 'Last 7 days' },
  { value: '30d', label: 'Last 30 days' },
  { value: '90d', label: 'Last 90 days' },
];

const selectedRange = computed({
  get: () => props.dateRange,
  set: (value: string) => {
    if (value === 'all' || value === '7d' || value === '30d' || value === '90d') {
      emit('update:dateRange', value);
    }
  },
});

function handleSearchSubmit(): void {
  emit('update:query', searchDraft.value);
}

function handleSearchInput(value: string): void {
  searchDraft.value = value;
  if (value === '' && props.query !== '') {
    emit('update:query', '');
  }
}
</script>

<template>
  <div class="sb-act-filters">
    <div class="sb-act-filters__controls">
      <form class="sb-act-filters__search" role="search" @submit.prevent="handleSearchSubmit">
        <BaseInput
          :model-value="searchDraft"
          type="search"
          placeholder="Search workouts, routes, or terrain…"
          aria-label="Search activities"
          :disabled="disabled"
          @update:model-value="handleSearchInput"
        >
          <template #prefix>
            <Search :size="16" aria-hidden="true" />
          </template>
        </BaseInput>
        <BaseButton type="submit" variant="secondary" size="md" :disabled="disabled">
          Search
        </BaseButton>
      </form>

      <div class="sb-act-filters__range">
        <BaseSelect
          v-model="selectedRange"
          :options="dateRangeOptions"
          aria-label="Filter activities by date range"
          :disabled="disabled"
        />
      </div>
    </div>

    <div class="sb-act-filters__chips-row">
      <div class="sb-act-filters__chips" role="group" aria-label="Filter by sport">
        <button
          type="button"
          :aria-pressed="sport === 'all'"
          :disabled="disabled"
          :class="['sb-sport-chip', { 'sb-sport-chip--active': sport === 'all' }]"
          @click="emit('update:sport', 'all')"
        >
          All Sports
        </button>

        <button
          v-for="item in SPORT_META_LIST"
          :key="item.sport"
          type="button"
          :aria-pressed="sport === item.sport"
          :disabled="disabled"
          :class="['sb-sport-chip', { 'sb-sport-chip--active': sport === item.sport }]"
          @click="emit('update:sport', item.sport)"
        >
          <span
            class="sb-sport-chip__dot"
            :style="{ backgroundColor: item.seriesColorVar }"
            aria-hidden="true"
          />
          <span>{{ item.label }}</span>
        </button>
      </div>

      <BaseButton
        v-if="hasActiveFilters"
        variant="ghost"
        size="sm"
        :disabled="disabled"
        @click="emit('clear')"
      >
        <template #leading>
          <RotateCcw :size="14" aria-hidden="true" />
        </template>
        Clear
      </BaseButton>
    </div>
  </div>
</template>

<style scoped>
.sb-act-filters {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-xs);
}

.sb-act-filters__controls {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-act-filters__search {
  display: flex;
  align-items: stretch;
  gap: var(--space-2);
  flex: 1;
}

.sb-act-filters__search :deep(.sb-field) {
  flex: 1;
  min-width: 0;
}

.sb-act-filters__range {
  width: 100%;
}

.sb-act-filters__chips-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-act-filters__chips {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-sport-chip {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  height: 32px;
  padding: 0 var(--space-3);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-pill);
  background-color: var(--bg-subtle);
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 500;
  cursor: pointer;
  transition: var(--transition-colors);
  white-space: nowrap;
}

.sb-sport-chip:hover:not(:disabled) {
  background-color: var(--bg-hover);
  color: var(--text-primary);
  border-color: var(--border-strong);
}

.sb-sport-chip--active {
  background-color: var(--brand-soft);
  color: var(--brand-text);
  border-color: var(--brand-primary);
  font-weight: 600;
}

.sb-sport-chip:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.sb-sport-chip__dot {
  width: 7px;
  height: 7px;
  border-radius: var(--radius-pill);
  flex-shrink: 0;
}

@media (pointer: coarse) {
  .sb-sport-chip {
    min-height: var(--space-11);
    padding: 0 var(--space-3-5);
  }
}

@media (min-width: 768px) {
  .sb-act-filters__controls {
    flex-direction: row;
    align-items: flex-end;
  }

  .sb-act-filters__range {
    width: 180px;
    flex-shrink: 0;
  }
}
</style>
