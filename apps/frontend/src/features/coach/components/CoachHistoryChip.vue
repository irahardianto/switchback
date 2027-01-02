<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import { Database, Loader } from 'lucide-vue-next';
import type { BackfillState, HistoryCoverage, SyncStatusResponse } from '@/features/dashboard';
import { buildCoachHistoryChipModel } from './coachHistoryHelpers';

interface Props {
  coverage: HistoryCoverage | null;
  backfill?: BackfillState | null | undefined;
  syncStatus?: SyncStatusResponse | null | undefined;
  compactDrawer?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  backfill: null,
  syncStatus: null,
  compactDrawer: false,
});

const emit = defineEmits<{
  navigate: [];
  close: [];
}>();

const model = computed(() =>
  buildCoachHistoryChipModel(props.coverage, props.backfill, props.syncStatus),
);

function handleNavigateClick(): void {
  emit('navigate');
  if (props.compactDrawer && typeof window !== 'undefined' && window.innerWidth < 1280) {
    emit('close');
  }
}
</script>

<template>
  <div class="sb-coach-hist" :title="model.tooltip">
    <Loader v-if="model.isImporting" :size="12" class="sb-coach-hist__spinner" aria-hidden="true" />
    <Database v-else :size="12" class="sb-coach-hist__icon" aria-hidden="true" />

    <span class="sb-coach-hist__text">
      <span>{{ model.prefix }}</span>
      <template v-if="model.metricSpan">
        <span>&nbsp;</span>
        <span class="font-telemetry">{{ model.metricSpan }}</span>
      </template>
      <template v-if="model.activitiesText">
        <span class="sb-coach-hist__sep" aria-hidden="true">·</span>
        <span class="font-telemetry">{{ model.activitiesText }}</span>
      </template>
      <template v-if="model.statusText">
        <span class="sb-coach-hist__sep" aria-hidden="true">·</span>
        <span class="font-telemetry">{{ model.statusText }}</span>
      </template>
    </span>

    <template v-if="model.actionLabel">
      <span class="sb-coach-hist__sep" aria-hidden="true">·</span>
      <RouterLink
        to="/settings#data-sync"
        class="sb-coach-hist__link"
        :aria-label="model.ariaLabel ?? model.actionLabel"
        @click="handleNavigateClick"
      >
        {{ model.actionLabel }}
      </RouterLink>
    </template>
  </div>
</template>

<style scoped>
.sb-coach-hist {
  position: relative;
  display: inline-flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: var(--space-1-5);
  max-width: 100%;
  min-height: 28px;
  padding: 2px 10px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: var(--text-caption);
  line-height: 1.25;
  white-space: nowrap;
  overflow: hidden;
}

.sb-coach-hist__icon,
.sb-coach-hist__spinner {
  flex-shrink: 0;
  color: var(--text-muted);
}

.sb-coach-hist__spinner {
  animation: spin 1.2s var(--ease-linear) infinite;
}

.sb-coach-hist__text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sb-coach-hist__sep {
  flex-shrink: 0;
  margin: 0 2px;
  color: var(--text-muted);
}

.sb-coach-hist__link {
  position: relative;
  flex-shrink: 0;
  font-weight: 600;
  color: var(--brand-primary);
  text-decoration: none;
}

.sb-coach-hist__link:hover,
.sb-coach-hist__link:focus-visible {
  text-decoration: underline;
  text-underline-offset: 2px;
}

.sb-coach-hist__link:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
  border-radius: var(--radius-xs);
}

@media (pointer: coarse) {
  .sb-coach-hist__link::after {
    content: '';
    position: absolute;
    inset: -10px -8px;
    min-height: 44px;
  }
}
</style>
