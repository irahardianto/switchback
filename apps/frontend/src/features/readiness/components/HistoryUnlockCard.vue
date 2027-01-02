<script setup lang="ts">
import { computed, ref } from 'vue';
import { History, X } from 'lucide-vue-next';
import { BaseCard } from '@/components/ui';
import { resolveHistoryUnlockState } from '../comparisonsModel';
import type { HistoryCoverage } from '../comparisonsTypes';

interface Props {
  coverage: HistoryCoverage;
  asOfDate: string;
}

const props = defineProps<Props>();

const STORAGE_KEY = 'switchback-dismiss-history-hint-v1';

function readDismissedBucket(): string | null {
  if (typeof window === 'undefined') {
    return null;
  }
  try {
    return window.localStorage.getItem(STORAGE_KEY);
  } catch {
    return null;
  }
}

function writeDismissedBucket(bucket: string): void {
  if (typeof window === 'undefined') {
    return;
  }
  try {
    window.localStorage.setItem(STORAGE_KEY, bucket);
  } catch {
    // Ignore storage quota or privacy-mode errors safely.
  }
}

const dismissedBucket = ref<string | null>(readDismissedBucket());

const unlockState = computed(() => resolveHistoryUnlockState(props.coverage, props.asOfDate));

const isVisible = computed(
  () => unlockState.value.show && unlockState.value.bucket !== dismissedBucket.value,
);

function dismissHint(): void {
  if (!unlockState.value.bucket) {
    return;
  }
  dismissedBucket.value = unlockState.value.bucket;
  writeDismissedBucket(unlockState.value.bucket);
}
</script>

<template>
  <BaseCard v-if="isVisible" variant="subtle" padding="sm" accent="brand">
    <div class="sb-history-unlock">
      <History :size="18" class="sb-history-unlock__icon" aria-hidden="true" />

      <div class="sb-history-unlock__body">
        <h2 class="sb-history-unlock__title">{{ unlockState.title }}</h2>
        <p class="sb-history-unlock__desc prose-measure">{{ unlockState.body }}</p>
      </div>

      <div class="sb-history-unlock__actions">
        <RouterLink to="/settings#data-sync" class="sb-history-unlock__cta">
          {{ unlockState.ctaLabel }}
        </RouterLink>
        <button
          type="button"
          class="sb-history-unlock__dismiss"
          aria-label="Dismiss history suggestion"
          @click="dismissHint"
        >
          <X :size="16" aria-hidden="true" />
        </button>
      </div>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-history-unlock {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  gap: var(--space-3);
}

.sb-history-unlock__icon {
  color: var(--brand-primary);
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-history-unlock__body {
  flex: 1;
  min-width: 220px;
}

.sb-history-unlock__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-history-unlock__desc {
  margin: var(--space-1) 0 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-history-unlock__actions {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  flex-shrink: 0;
}

.sb-history-unlock__cta {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 36px;
  padding: 0 var(--space-3);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-strong);
  background-color: var(--bg-surface);
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 600;
  text-decoration: none;
  white-space: nowrap;
  transition: var(--transition-colors);
}

.sb-history-unlock__cta:hover {
  background-color: var(--bg-hover);
  border-color: var(--brand-primary);
  color: var(--brand-primary);
}

.sb-history-unlock__dismiss {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-history-unlock__dismiss:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

@media (max-width: 639px) {
  .sb-history-unlock__actions {
    width: 100%;
    justify-content: space-between;
  }

  .sb-history-unlock__cta {
    flex: 1;
    min-height: var(--space-11);
  }
}

@media (pointer: coarse) {
  .sb-history-unlock__dismiss {
    width: var(--space-11);
    height: var(--space-11);
  }
}
</style>
