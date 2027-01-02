<script setup lang="ts">
import { computed, ref, useTemplateRef, watch } from 'vue';
import { RouterLink } from 'vue-router';
import { AlertCircle, CheckCircle2, Clock, RefreshCw } from 'lucide-vue-next';
import {
  BaseBadge,
  BaseButton,
  BaseCard,
  BaseModal,
  BaseToggle,
  SkeletonLoader,
} from '@/components/ui';
import { DEFAULT_SYNC_DAYS } from '@/features/dashboard';
import type {
  BackfillHorizon,
  BackfillRunSnapshot,
  BackfillState,
  HistoryCoverage,
  SyncStatusResponse,
} from '@/features/dashboard';
import { formatTimestampShort } from '@/lib/format';
import BackfillProgressPanel from './BackfillProgressPanel.vue';
import HorizonPicker from './HorizonPicker.vue';
import {
  formatCoverageRangeLabel,
  resolveBackfillPanelMode,
  resolveEarliestDate,
} from './dataSyncHelpers';

interface Props {
  syncStatus: SyncStatusResponse | null;
  backfill: BackfillState | null;
  coverage: HistoryCoverage | null;
  runState: BackfillRunSnapshot;
  loadingStatus?: boolean | undefined;
  statusError?: string | null | undefined;
  syncing?: boolean | undefined;
  cooldownSecs?: number | undefined;
  syncError?: string | null | undefined;
  backfillError?: string | null | undefined;
  mutatingBackfill?: boolean | undefined;
  highlighted?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  loadingStatus: false,
  statusError: null,
  syncing: false,
  cooldownSecs: 0,
  syncError: null,
  backfillError: null,
  mutatingBackfill: false,
  highlighted: false,
});

const emit = defineEmits<{
  syncNow: [];
  retryStatus: [];
  startBackfill: [horizonDays: BackfillHorizon, backgroundAssist: boolean];
  pauseBackfill: [];
  resumeBackfill: [];
  retryFailedChunk: [];
  cancelBackfill: [];
  updateBackgroundAssist: [enabled: boolean];
  dismissCompletion: [];
  jumpToApiKeys: [];
}>();

const headingEl = useTemplateRef<HTMLHeadingElement>('headingEl');
const selectedHorizon = ref<BackfillHorizon>(props.backfill?.horizon_days ?? 42);
const backgroundAssistDraft = ref<boolean>(props.backfill?.background_assist ?? true);
const stopModalOpen = ref(false);

watch(
  () => props.backfill?.background_assist,
  (next) => {
    if (typeof next === 'boolean') {
      backgroundAssistDraft.value = next;
    }
  },
);

const providerConnected = computed(() => props.syncStatus?.provider_connected ?? false);
const providerLabel = computed(() => {
  if (!props.syncStatus) return 'Not connected';
  if (!props.syncStatus.provider_connected) return 'Not connected';
  return props.syncStatus.provider_mode === 'mock' ? 'Garmin (Mock)' : 'Garmin Connect';
});

const lastSyncLabel = computed(() => {
  const status = props.syncStatus;
  if (!status?.last_successful_sync_at) return 'Never synced';
  return formatTimestampShort(status.last_successful_sync_at, status.timezone);
});

const syncButtonLabel = computed(() => {
  if (props.syncing) return 'Syncing…';
  if (props.cooldownSecs > 0) return `Wait ${props.cooldownSecs}s`;
  return 'Sync Now';
});

const syncDisabled = computed(
  () => !providerConnected.value || props.syncing || props.cooldownSecs > 0,
);

const earliestDate = computed(() => resolveEarliestDate(props.coverage, props.backfill));
const latestDate = computed(() => props.syncStatus?.last_synced_date ?? null);
const coverageRangeLabel = computed(() =>
  formatCoverageRangeLabel(earliestDate.value, latestDate.value),
);
const totalActivities = computed(
  () => props.coverage?.total_activities ?? props.backfill?.activities_imported ?? 0,
);
const totalWellnessDays = computed(
  () => props.coverage?.total_wellness_days ?? props.backfill?.wellness_days_imported ?? 0,
);

const panelMode = computed(() => resolveBackfillPanelMode(props.backfill, props.runState));
const isActivelyRunning = computed(
  () => panelMode.value === 'running' || panelMode.value === 'rate_limited',
);
const showHorizonPicker = computed(() => !isActivelyRunning.value);

const stopModalBody = computed(() => {
  const done = props.backfill?.chunks_completed ?? 0;
  const total = props.backfill?.chunks_total ?? 0;
  const acts = props.backfill?.activities_imported ?? 0;
  const days = props.backfill?.wellness_days_imported ?? 0;
  return `${done} of ${total} chunks (${acts} activities, ${days} wellness days) have already been saved and will stay in Switchback. Stopping clears the remaining queued chunks — you can start a new import anytime.`;
});

function handleBackgroundAssistChange(next: boolean): void {
  backgroundAssistDraft.value = next;
  if (props.backfill && props.backfill.status !== 'cancelled') {
    emit('updateBackgroundAssist', next);
  }
}

function handleStartBackfill(horizonDays: BackfillHorizon): void {
  if (horizonDays === DEFAULT_SYNC_DAYS) {
    if (!syncDisabled.value) {
      emit('syncNow');
    }
    return;
  }
  emit('startBackfill', horizonDays, backgroundAssistDraft.value);
}

function handleConfirmStop(): void {
  stopModalOpen.value = false;
  emit('cancelBackfill');
}

function focusHeading(): void {
  headingEl.value?.focus({ preventScroll: true });
}

defineExpose({ focusHeading });
</script>

<template>
  <BaseCard id="data-sync" :class="['sb-data-sync', { 'sb-data-sync--highlighted': highlighted }]">
    <template #header>
      <div class="sb-ds-hdr">
        <div class="sb-ds-hdr__copy">
          <h2 ref="headingEl" tabindex="-1" class="sb-ds-hdr__title">Data &amp; Sync</h2>
          <p class="sb-ds-hdr__sub">
            42-day default covers daily readiness, HRV baselines, and acute/chronic load. Import
            deeper history anytime — pause or cancel whenever you like.
          </p>
        </div>

        <div class="sb-ds-hdr__actions">
          <BaseBadge :tone="providerConnected ? 'ready' : 'neutral'" dot>
            <CheckCircle2 v-if="providerConnected" :size="12" aria-hidden="true" />
            <span>{{ providerLabel }}</span>
          </BaseBadge>
          <BaseButton
            variant="secondary"
            size="sm"
            :loading="syncing"
            :disabled="syncDisabled"
            :aria-label="
              cooldownSecs > 0
                ? `Sync rate limited, retry in ${cooldownSecs} seconds`
                : 'Sync Garmin telemetry now'
            "
            @click="emit('syncNow')"
          >
            <template #leading>
              <RefreshCw :size="14" aria-hidden="true" />
            </template>
            {{ syncButtonLabel }}
          </BaseButton>
        </div>
      </div>
    </template>

    <SkeletonLoader
      v-if="loadingStatus && !syncStatus"
      variant="card"
      label="Loading sync status"
    />

    <div v-else-if="statusError && !syncStatus" class="sb-ds-alert sb-ds-alert--rest" role="alert">
      <AlertCircle :size="16" aria-hidden="true" />
      <span>Unable to load sync status. {{ statusError }}</span>
      <BaseButton variant="secondary" size="sm" @click="emit('retryStatus')">Retry</BaseButton>
    </div>

    <div v-else class="sb-ds-body">
      <div class="sb-ds-last-sync font-telemetry">
        <Clock :size="12" aria-hidden="true" />
        <span>Last sync {{ lastSyncLabel }}</span>
      </div>

      <div v-if="!providerConnected" class="sb-ds-alert sb-ds-alert--caution">
        <AlertCircle :size="16" class="sb-ds-alert__icon" aria-hidden="true" />
        <div class="sb-ds-alert__copy">
          <span>Connect your Garmin Personal API token to sync telemetry and import history.</span>
          <RouterLink to="/settings#api-keys" class="sb-ds-link" @click="emit('jumpToApiKeys')">
            Configure Garmin
          </RouterLink>
        </div>
      </div>

      <p v-if="syncError" class="sb-ds-alert sb-ds-alert--caution" role="alert">
        <AlertCircle :size="15" aria-hidden="true" />
        <span>{{ syncError }}</span>
      </p>

      <p v-if="backfillError" class="sb-ds-alert sb-ds-alert--rest" role="alert">
        <AlertCircle :size="15" aria-hidden="true" />
        <span>{{ backfillError }}</span>
      </p>

      <div class="sb-ds-coverage" aria-label="Synced data coverage">
        <span class="sb-ds-eyebrow">Coverage</span>
        <div class="sb-ds-pills">
          <span class="font-telemetry sb-ds-pill">{{ coverageRangeLabel }}</span>
          <span class="font-telemetry sb-ds-pill">{{ totalActivities }} activities</span>
          <span class="font-telemetry sb-ds-pill">{{ totalWellnessDays }} wellness days</span>
        </div>
      </div>

      <BackfillProgressPanel
        :mode="panelMode"
        :backfill="backfill"
        :run-state="runState"
        :coverage-range-label="coverageRangeLabel"
        :busy="mutatingBackfill"
        @pause="emit('pauseBackfill')"
        @resume="emit('resumeBackfill')"
        @request-stop="stopModalOpen = true"
        @retry="emit('retryFailedChunk')"
        @dismiss-completion="emit('dismissCompletion')"
      />

      <HorizonPicker
        v-if="showHorizonPicker"
        v-model="selectedHorizon"
        :earliest-synced-date="earliestDate"
        :latest-synced-date="latestDate"
        :provider-connected="providerConnected"
        :busy="mutatingBackfill"
        @start="handleStartBackfill"
      />
    </div>

    <template #footer>
      <div class="sb-ds-footer">
        <BaseToggle
          :model-value="backgroundAssistDraft"
          label="Auto-continue in background"
          description="Advance paused historical chunks automatically during scheduled syncs."
          :disabled="mutatingBackfill || backfill?.status === 'cancelled'"
          @update:model-value="handleBackgroundAssistChange"
        />
      </div>
    </template>

    <BaseModal v-model="stopModalOpen" title="Stop historical import?" size="sm">
      <p class="sb-ds-modal-body">{{ stopModalBody }}</p>
      <template #footer>
        <BaseButton variant="secondary" size="sm" @click="stopModalOpen = false">
          Keep Importing
        </BaseButton>
        <BaseButton
          variant="danger"
          size="sm"
          :loading="mutatingBackfill"
          @click="handleConfirmStop"
        >
          Stop Import
        </BaseButton>
      </template>
    </BaseModal>
  </BaseCard>
</template>

<style scoped>
.sb-data-sync {
  scroll-margin-top: calc(var(--topbar-height) + var(--space-6));
  transition:
    border-color var(--duration-slow) var(--ease-standard),
    box-shadow var(--duration-slow) var(--ease-standard);
}

.sb-data-sync--highlighted {
  border-color: var(--brand-primary);
  box-shadow: 0 0 0 3px var(--focus-ring-soft);
}

.sb-ds-hdr {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  width: 100%;
}

.sb-ds-hdr__copy {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.sb-ds-hdr__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  outline: none;
}

.sb-ds-hdr__title:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
  border-radius: var(--radius-xs);
}

.sb-ds-hdr__sub {
  margin: 0;
  max-width: var(--measure-prose);
  font-size: var(--text-caption);
  color: var(--text-muted);
  line-height: 1.45;
}

.sb-ds-hdr__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-ds-body {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-ds-last-sync {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-ds-alert {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  margin: 0;
  padding: var(--space-3);
  border-radius: var(--radius-md);
  font-size: var(--text-caption);
  font-weight: 500;
}

.sb-ds-alert--caution {
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
}

.sb-ds-alert--rest {
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
}

.sb-ds-alert__icon {
  flex-shrink: 0;
}

.sb-ds-alert__copy {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-ds-link {
  font-weight: 600;
  color: var(--brand-text);
  text-decoration: underline;
  text-underline-offset: 2px;
}

.sb-ds-coverage {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-ds-eyebrow {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-ds-pills {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
}

.sb-ds-pill {
  display: inline-flex;
  align-items: center;
  padding: var(--space-1) var(--space-2-5);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
  color: var(--text-secondary);
  font-size: var(--text-caption);
}

.sb-ds-footer {
  width: 100%;
}

.sb-ds-modal-body {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

@media (min-width: 768px) {
  .sb-ds-hdr {
    flex-direction: row;
    align-items: flex-start;
    justify-content: space-between;
  }

  .sb-ds-hdr__actions {
    flex-shrink: 0;
  }
}
</style>
