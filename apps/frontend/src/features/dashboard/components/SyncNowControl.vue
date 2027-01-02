<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import { AlertCircle, CheckCircle2, Clock, RefreshCw } from 'lucide-vue-next';
import { BaseBadge, BaseButton } from '@/components/ui';
import { formatTimestampShort } from '@/lib/format';
import type { BackfillState, SyncStatusResponse } from '../types';

interface Props {
  syncStatus: SyncStatusResponse | null;
  backfill?: BackfillState | null | undefined;
  syncing?: boolean | undefined;
  cooldownSecs?: number | undefined;
  error?: string | null | undefined;
  compact?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  backfill: null,
  syncing: false,
  cooldownSecs: 0,
  error: null,
  compact: false,
});

const emit = defineEmits<{
  sync: [];
}>();

const isDisabled = computed(() => props.syncing || props.cooldownSecs > 0);

const lastSyncLabel = computed<string>(() => {
  const status = props.syncStatus;
  const ts = status?.last_successful_sync_at;
  if (!status || !ts) return 'Never synced';
  return formatTimestampShort(ts, status.timezone);
});

const buttonLabel = computed<string>(() => {
  if (props.syncing) return 'Syncing…';
  if (props.cooldownSecs > 0) return `Wait ${props.cooldownSecs}s`;
  return 'Sync Now';
});

const providerLabel = computed<string>(() => {
  if (!props.syncStatus) return 'Garmin Sync';
  return props.syncStatus.provider_mode === 'mock' ? 'Garmin (Mock)' : 'Garmin Connect';
});

const activeBackfill = computed<BackfillState | null>(
  () => props.backfill ?? props.syncStatus?.backfill ?? null,
);

const backfillPill = computed<{
  tone: 'brand' | 'info';
  primaryText: string;
  suffixText: string;
  ariaLabel: string;
} | null>(() => {
  if (props.compact) return null;
  const bf = activeBackfill.value;
  if (!bf) return null;
  const done = bf.chunks_completed;
  const total = bf.chunks_total;
  if (bf.status === 'paused') {
    return {
      tone: 'brand',
      primaryText: `Import paused (${done}/${total})`,
      suffixText: '· Resume',
      ariaLabel: `Historical import paused, ${done} of ${total} chunks completed. Open Data and Sync to resume.`,
    };
  }
  if (bf.status === 'in_progress') {
    return {
      tone: 'info',
      primaryText: `Syncing history (${done}/${total})`,
      suffixText: '',
      ariaLabel: `Syncing training history, ${done} of ${total} chunks completed. View progress in Data and Sync.`,
    };
  }
  return null;
});
</script>

<template>
  <div :class="['sb-sync-ctrl', { 'sb-sync-ctrl--compact': compact }]">
    <div v-if="!compact" class="sb-sync-ctrl__meta">
      <BaseBadge :tone="syncStatus?.provider_connected ? 'ready' : 'neutral'" dot>
        <CheckCircle2 v-if="syncStatus?.provider_connected" :size="12" aria-hidden="true" />
        <span>{{ providerLabel }}</span>
      </BaseBadge>
      <span class="font-telemetry sb-sync-ctrl__ts">
        <Clock :size="12" aria-hidden="true" />
        Last sync {{ lastSyncLabel }}
      </span>
      <RouterLink
        v-if="backfillPill"
        to="/settings#data-sync"
        class="sb-sync-backfill-pill"
        :aria-label="backfillPill.ariaLabel"
      >
        <BaseBadge :tone="backfillPill.tone" dot>
          <span class="font-telemetry">{{ backfillPill.primaryText }}</span>
          <span v-if="backfillPill.suffixText">{{ backfillPill.suffixText }}</span>
        </BaseBadge>
      </RouterLink>
    </div>

    <span v-else class="font-telemetry sb-sync-ctrl__compact-ts">
      {{ lastSyncLabel }}
    </span>

    <BaseButton
      variant="secondary"
      size="sm"
      :loading="syncing"
      :disabled="isDisabled"
      :aria-label="
        cooldownSecs > 0
          ? `Sync rate limited, retry in ${cooldownSecs} seconds`
          : 'Sync Garmin telemetry now'
      "
      @click="emit('sync')"
    >
      <template #leading>
        <RefreshCw :size="14" aria-hidden="true" />
      </template>
      {{ buttonLabel }}
    </BaseButton>

    <p v-if="!compact && error" class="sb-sync-ctrl__error" role="alert">
      <AlertCircle :size="13" aria-hidden="true" />
      <span>{{ error }}</span>
    </p>
  </div>
</template>

<style scoped>
.sb-sync-ctrl {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2-5);
}

.sb-sync-ctrl--compact {
  flex-wrap: nowrap;
  gap: var(--space-2);
}

.sb-sync-ctrl__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-sync-ctrl__ts,
.sb-sync-ctrl__compact-ts {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-mono-table);
  color: var(--text-muted);
}

.sb-sync-backfill-pill {
  position: relative;
  display: inline-flex;
  align-items: center;
  border-radius: var(--radius-pill);
  text-decoration: none;
  transition: opacity var(--duration-fast) var(--ease-standard);
}

.sb-sync-backfill-pill:hover {
  opacity: 0.88;
}

.sb-sync-backfill-pill:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
}

@media (pointer: coarse) {
  .sb-sync-backfill-pill::after {
    content: '';
    position: absolute;
    inset: -10px -6px;
    min-height: 44px;
  }
}

.sb-sync-ctrl__compact-ts {
  display: none;
}

@media (min-width: 768px) {
  .sb-sync-ctrl__compact-ts {
    display: inline-flex;
  }
}

.sb-sync-ctrl__error {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  margin: 0;
  padding: var(--space-1) var(--space-2);
  border-radius: var(--radius-sm);
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
  font-size: var(--text-caption);
  font-weight: 600;
}
</style>
