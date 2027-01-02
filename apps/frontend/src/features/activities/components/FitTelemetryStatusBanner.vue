<script setup lang="ts">
import { computed } from 'vue';
import { AlertTriangle, Info, RefreshCw, Upload } from 'lucide-vue-next';
import { BaseBadge, BaseButton, BaseCard, SkeletonLoader } from '@/components/ui';
import type { FitFetchState } from '../types';

interface Props {
  fitFetchState: FitFetchState;
  errorMessage?: string | null | undefined;
  retryAfterSecs?: number | null | undefined;
  canFetchFromProvider?: boolean | undefined;
  parsedNoChannels?: boolean | undefined;
  providerLabel?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  errorMessage: null,
  retryAfterSecs: null,
  canFetchFromProvider: true,
  parsedNoChannels: false,
  providerLabel: 'Garmin',
});

const emit = defineEmits<{
  fetchFit: [];
  uploadFit: [];
}>();

const isCautionState = computed(
  () => props.fitFetchState === 'error' || props.fitFetchState === 'rate_limited',
);

const errorHeading = computed(() => {
  if (props.fitFetchState === 'rate_limited') {
    return `${props.providerLabel} rate limit reached`;
  }
  return `Couldn't fetch FIT telemetry from ${props.providerLabel} right now`;
});

const errorDescription = computed(() => {
  if (props.errorMessage) {
    return `${props.errorMessage} Summary metrics remain intact above.`;
  }
  return 'Summary metrics remain intact above. Retry shortly or upload the original .fit file.';
});

const retryHint = computed(() => {
  if (props.fitFetchState !== 'rate_limited' || props.retryAfterSecs === null) {
    return null;
  }
  return `Suggested wait: ${props.retryAfterSecs}s`;
});
</script>

<template>
  <BaseCard v-if="fitFetchState === 'fetching'" class="sb-fit-banner sb-fit-banner--info">
    <div class="sb-fit-banner__stack" role="status" aria-busy="true">
      <div class="sb-fit-banner__row">
        <span class="spinner sb-fit-banner__spinner" aria-hidden="true" />
        <div class="sb-fit-banner__body">
          <h2 class="sb-fit-banner__title">
            Fetching high-resolution FIT telemetry from {{ providerLabel }}…
          </h2>
          <p class="sb-fit-banner__desc">
            Parsing heart rate, pace/power, elevation, zones, and lap splits.
          </p>
        </div>
      </div>

      <SkeletonLoader variant="chart" height="220px" label="Loading high-resolution FIT streams" />
    </div>
  </BaseCard>

  <BaseCard v-else-if="isCautionState" accent="caution">
    <div class="sb-fit-banner__row" role="alert">
      <AlertTriangle :size="18" class="sb-fit-banner__caution-icon" aria-hidden="true" />
      <div class="sb-fit-banner__body">
        <div class="sb-fit-banner__title-row">
          <h2 class="sb-fit-banner__title">{{ errorHeading }}</h2>
          <BaseBadge v-if="retryHint" tone="caution">
            <span class="font-telemetry">{{ retryHint }}</span>
          </BaseBadge>
        </div>
        <p class="sb-fit-banner__desc">{{ errorDescription }}</p>
      </div>
      <div class="sb-fit-banner__actions">
        <BaseButton
          v-if="canFetchFromProvider"
          variant="secondary"
          size="sm"
          @click="emit('fetchFit')"
        >
          <template #leading>
            <RefreshCw :size="14" aria-hidden="true" />
          </template>
          Fetch FIT Telemetry
        </BaseButton>
        <BaseButton variant="ghost" size="sm" @click="emit('uploadFit')">
          <template #leading>
            <Upload :size="14" aria-hidden="true" />
          </template>
          Upload .fit file
        </BaseButton>
      </div>
    </div>
  </BaseCard>

  <BaseCard v-else-if="fitFetchState === 'unavailable'" variant="subtle" padding="sm">
    <div class="sb-fit-banner__row">
      <Info :size="16" class="sb-fit-banner__info-icon" aria-hidden="true" />
      <p class="sb-fit-banner__desc sb-fit-banner__body">
        No FIT archive is available from {{ providerLabel }} for this session. Summary metrics
        remain available above — upload the original .fit file to view streams, zones, and laps.
      </p>
      <BaseButton variant="secondary" size="sm" @click="emit('uploadFit')">
        <template #leading>
          <Upload :size="14" aria-hidden="true" />
        </template>
        Upload .fit file
      </BaseButton>
    </div>
  </BaseCard>

  <BaseCard v-else-if="parsedNoChannels" variant="subtle" padding="sm">
    <div class="sb-fit-banner__row">
      <Info :size="16" class="sb-fit-banner__info-icon" aria-hidden="true" />
      <p class="sb-fit-banner__desc sb-fit-banner__body">
        FIT file parsed, but no continuous telemetry channels were recorded for this activity.
      </p>
      <BaseButton variant="secondary" size="sm" @click="emit('uploadFit')">
        <template #leading>
          <Upload :size="14" aria-hidden="true" />
        </template>
        Upload .fit file
      </BaseButton>
    </div>
  </BaseCard>

  <BaseCard v-else variant="subtle" padding="sm">
    <div class="sb-fit-banner__row">
      <Info :size="16" class="sb-fit-banner__info-icon" aria-hidden="true" />
      <p class="sb-fit-banner__desc sb-fit-banner__body">
        Summary imported. High-resolution stream data isn&apos;t available for this activity.
      </p>
      <div class="sb-fit-banner__actions">
        <BaseButton
          v-if="canFetchFromProvider"
          variant="secondary"
          size="sm"
          @click="emit('fetchFit')"
        >
          <template #leading>
            <RefreshCw :size="14" aria-hidden="true" />
          </template>
          Fetch FIT Telemetry
        </BaseButton>
        <BaseButton variant="secondary" size="sm" @click="emit('uploadFit')">
          <template #leading>
            <Upload :size="14" aria-hidden="true" />
          </template>
          Upload .fit file
        </BaseButton>
      </div>
    </div>
  </BaseCard>
</template>

<style scoped>
.sb-fit-banner--info {
  border-left: 3px solid var(--signal-info);
}

.sb-fit-banner__stack {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-fit-banner__row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.sb-fit-banner__body {
  flex: 1;
  min-width: 200px;
}

.sb-fit-banner__title-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-fit-banner__title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-fit-banner__desc {
  margin: 2px 0 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-fit-banner__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-fit-banner__spinner {
  color: var(--signal-info);
  flex-shrink: 0;
}

.sb-fit-banner__info-icon {
  color: var(--signal-info);
  flex-shrink: 0;
}

.sb-fit-banner__caution-icon {
  color: var(--signal-caution);
  flex-shrink: 0;
}

@media (pointer: coarse) {
  .sb-fit-banner__actions :deep(button) {
    min-height: var(--space-11);
  }
}
</style>
