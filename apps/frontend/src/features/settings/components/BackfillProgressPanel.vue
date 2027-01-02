<script setup lang="ts">
import { computed } from 'vue';
import { RouterLink } from 'vue-router';
import { AlertCircle, CheckCircle2, Clock, Pause, Play, X } from 'lucide-vue-next';
import { BaseBadge, BaseButton } from '@/components/ui';
import type { BackfillRunSnapshot, BackfillState } from '@/features/dashboard';
import {
  buildBackfillAnnouncement,
  computeProgressPercent,
  computeProgressScale,
  formatHorizonLabel,
  formatRemainingEstimate,
} from './dataSyncHelpers';
import type { BackfillPanelMode } from './dataSyncHelpers';

interface Props {
  mode: BackfillPanelMode;
  backfill: BackfillState | null;
  runState: BackfillRunSnapshot;
  coverageRangeLabel: string;
  busy?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  busy: false,
});

const emit = defineEmits<{
  pause: [];
  resume: [];
  requestStop: [];
  retry: [];
  dismissCompletion: [];
}>();

const done = computed(() => props.backfill?.chunks_completed ?? 0);
const total = computed(() => props.backfill?.chunks_total ?? 0);
const pct = computed(() => computeProgressPercent(done.value, total.value));
const scaleRatio = computed(() => computeProgressScale(done.value, total.value));
const horizonLabel = computed(() =>
  props.backfill ? formatHorizonLabel(props.backfill.horizon_days) : '',
);
const remainingLabel = computed(() => formatRemainingEstimate(done.value, total.value));
const activitiesCount = computed(() => props.backfill?.activities_imported ?? 0);
const wellnessCount = computed(() => props.backfill?.wellness_days_imported ?? 0);
const failedChunkNum = computed(() => props.runState.failedChunkNumber ?? done.value + 1);
const liveAnnouncement = computed(() =>
  buildBackfillAnnouncement(props.mode, props.backfill, props.runState),
);
const activeBarTone = computed(() => props.mode === 'running' || props.mode === 'rate_limited');
const isPaused = computed(() => props.mode === 'paused');
const isInterrupted = computed(() => props.mode === 'interrupted');
const isSyncBusy = computed(() => props.runState.retryReason === 'sync_busy');
const showProgressBar = computed(
  () => activeBarTone.value || isPaused.value || isInterrupted.value,
);

const badgeMeta = computed<{ tone: 'caution' | 'info'; label: string }>(() => {
  if (isPaused.value) return { tone: 'caution', label: 'Import paused' };
  if (isInterrupted.value) return { tone: 'info', label: 'Import in progress' };
  return { tone: 'info', label: `Importing ${horizonLabel.value}` };
});

const telemetryLine = computed(() => {
  if (isInterrupted.value) {
    return `${done.value} of ${total.value} chunks completed · Resume in this tab or let scheduled sync continue in background`;
  }
  const counts = `${activitiesCount.value} activities · ${wellnessCount.value} wellness days`;
  if (props.runState.currentChunkLabel && activeBarTone.value) {
    return `Syncing ${props.runState.currentChunkLabel} · ${counts}`;
  }
  const stoppedAt = props.runState.currentChunkLabel
    ? `Stopped at ${props.runState.currentChunkLabel} · `
    : '';
  return `${done.value} of ${total.value} chunks completed · ${stoppedAt}${counts}`;
});
</script>

<template>
  <div v-if="mode !== 'hidden'" class="sb-bf-panel-wrap">
    <div class="sb-bf-sr-only" aria-live="polite" aria-atomic="true">
      {{ liveAnnouncement }}
    </div>

    <!-- Running / Interrupted / Rate-limited / Paused progress panel -->
    <section
      v-if="showProgressBar"
      class="sb-bf-well sb-bf-well--brand"
      aria-label="Historical import progress"
    >
      <div class="sb-bf-head">
        <BaseBadge :tone="badgeMeta.tone" dot>
          {{ badgeMeta.label }}
        </BaseBadge>
        <span class="font-telemetry sb-bf-counter"> Chunk {{ done }} of {{ total }} </span>
      </div>

      <div class="sb-bf-bar-row">
        <div
          class="sb-bf-track"
          role="progressbar"
          aria-label="Historical data import progress"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-valuenow="pct"
          :aria-valuetext="`Chunk ${done} of ${total}, ${pct}% complete`"
        >
          <div class="sb-bf-fill" :style="{ transform: `scaleX(${scaleRatio})` }" />
        </div>
        <span class="font-telemetry sb-bf-pct">{{ pct }}%</span>
        <span v-if="activeBarTone" class="font-telemetry sb-bf-eta">{{ remainingLabel }}</span>
      </div>

      <p class="font-telemetry sb-bf-telemetry">{{ telemetryLine }}</p>

      <div v-if="mode === 'rate_limited'" class="sb-bf-caution" role="status">
        <Clock :size="14" aria-hidden="true" class="sb-bf-caution__icon" />
        <span v-if="isSyncBusy">
          Another sync is currently running — retrying chunk
          <span class="font-telemetry">{{ done + 1 }}</span> in
          <span class="font-telemetry">{{ runState.retryAfterSecs }}s</span>. Already imported data
          is safe.
        </span>
        <span v-else>
          Garmin rate limit reached — retrying chunk
          <span class="font-telemetry">{{ done + 1 }}</span> in
          <span class="font-telemetry">{{ runState.retryAfterSecs }}s</span>. Already imported data
          is safe.
        </span>
      </div>

      <p v-if="isPaused" class="sb-bf-reassure">
        Progress is saved. Close this tab anytime and resume whenever you're ready.
      </p>

      <div class="sb-bf-actions">
        <BaseButton
          v-if="isPaused"
          variant="primary"
          size="sm"
          :loading="busy"
          @click="emit('resume')"
        >
          <template #leading>
            <Play :size="14" aria-hidden="true" />
          </template>
          Resume Import
        </BaseButton>
        <template v-else-if="isInterrupted">
          <BaseButton variant="primary" size="sm" :loading="busy" @click="emit('retry')">
            <template #leading>
              <Play :size="14" aria-hidden="true" />
            </template>
            Resume Import
          </BaseButton>
          <BaseButton variant="secondary" size="sm" :loading="busy" @click="emit('pause')">
            <template #leading>
              <Pause :size="14" aria-hidden="true" />
            </template>
            Pause
          </BaseButton>
        </template>
        <BaseButton v-else variant="secondary" size="sm" :loading="busy" @click="emit('pause')">
          <template #leading>
            <Pause :size="14" aria-hidden="true" />
          </template>
          Pause
        </BaseButton>
        <BaseButton variant="ghost" size="sm" :disabled="busy" @click="emit('requestStop')">
          Stop
        </BaseButton>
      </div>
    </section>

    <!-- Completed banner -->
    <section
      v-else-if="mode === 'completed'"
      class="sb-bf-well sb-bf-well--ready"
      aria-label="Historical import complete"
    >
      <div class="sb-bf-complete-row">
        <CheckCircle2 :size="18" class="sb-bf-complete__icon" aria-hidden="true" />
        <div class="sb-bf-complete__body">
          <p class="sb-bf-complete__title">
            Imported {{ horizonLabel }} ·
            <span class="font-telemetry">{{ activitiesCount }}</span> activities and
            <span class="font-telemetry">{{ wellnessCount }}</span> wellness days synced
            <span class="font-telemetry">({{ coverageRangeLabel }})</span>.
          </p>
          <div class="sb-bf-complete__links">
            <RouterLink to="/readiness?view=comparisons" class="sb-bf-link">
              View MoM &amp; YoY →
            </RouterLink>
            <RouterLink to="/coach" class="sb-bf-link"> Ask AI Coach → </RouterLink>
          </div>
        </div>
        <button
          type="button"
          class="sb-bf-dismiss"
          aria-label="Dismiss completion banner"
          @click="emit('dismissCompletion')"
        >
          <X :size="16" aria-hidden="true" />
        </button>
      </div>
    </section>

    <!-- Failed chunk banner -->
    <section v-else-if="mode === 'failed'" class="sb-bf-well sb-bf-well--rest" role="alert">
      <div class="sb-bf-err-row">
        <AlertCircle :size="18" class="sb-bf-err__icon" aria-hidden="true" />
        <div class="sb-bf-err__body">
          <p class="sb-bf-err__title">
            Paused on chunk <span class="font-telemetry">{{ failedChunkNum }}</span>
            <span v-if="runState.failedChunkLabel">({{ runState.failedChunkLabel }})</span>
          </p>
          <p class="sb-bf-err__msg">{{ runState.errorMessage }}</p>
        </div>
      </div>
      <div class="sb-bf-actions">
        <BaseButton variant="primary" size="sm" :loading="busy" @click="emit('retry')">
          Retry Chunk {{ failedChunkNum }}
        </BaseButton>
        <BaseButton variant="ghost" size="sm" :disabled="busy" @click="emit('requestStop')">
          Stop Import
        </BaseButton>
      </div>
    </section>
  </div>
</template>

<style scoped>
.sb-bf-sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

.sb-bf-well {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
}

.sb-bf-well--brand {
  border-left: 3px solid var(--brand-primary);
}

.sb-bf-well--ready {
  background-color: var(--signal-ready-soft);
  border-color: var(--signal-ready);
  color: var(--signal-ready-text);
}

.sb-bf-well--rest {
  border-left: 3px solid var(--signal-rest);
  background-color: var(--signal-rest-soft);
}

.sb-bf-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-bf-counter {
  font-size: var(--text-mono-table);
  color: var(--text-secondary);
  font-weight: 600;
}

.sb-bf-bar-row {
  display: flex;
  align-items: center;
  gap: var(--space-2-5);
}

.sb-bf-track {
  position: relative;
  flex: 1;
  height: 8px;
  border-radius: var(--radius-pill);
  background-color: var(--bg-muted);
  overflow: hidden;
}

.sb-bf-fill {
  width: 100%;
  height: 100%;
  border-radius: var(--radius-pill);
  background-color: var(--brand-primary);
  transform-origin: left center;
  transition: transform var(--duration-moderate) var(--ease-out-expo);
}

.sb-bf-pct,
.sb-bf-eta {
  font-size: var(--text-caption);
  color: var(--text-secondary);
  white-space: nowrap;
}

.sb-bf-telemetry {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-secondary);
}

.sb-bf-caution {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-sm);
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
  font-size: var(--text-caption);
  font-weight: 500;
}

.sb-bf-caution__icon {
  flex-shrink: 0;
  margin-top: 1px;
}

.sb-bf-reassure {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-bf-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
}

.sb-bf-complete-row,
.sb-bf-err-row {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2-5);
}

.sb-bf-complete__icon {
  flex-shrink: 0;
  margin-top: 2px;
  color: var(--signal-ready-text);
}

.sb-bf-complete__body,
.sb-bf-err__body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-bf-complete__title {
  margin: 0;
  font-size: var(--text-body-sm);
  font-weight: 500;
  color: var(--signal-ready-text);
}

.sb-bf-complete__links {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-3);
}

.sb-bf-link {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--brand-text);
  text-decoration: underline;
  text-underline-offset: 2px;
}

.sb-bf-link:hover {
  color: var(--brand-primary);
}

.sb-bf-dismiss {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--signal-ready-text);
  cursor: pointer;
}

.sb-bf-dismiss:hover {
  background-color: var(--bg-hover);
}

.sb-bf-err__icon {
  flex-shrink: 0;
  margin-top: 2px;
  color: var(--signal-rest-text);
}

.sb-bf-err__title {
  margin: 0;
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--signal-rest-text);
}

.sb-bf-err__msg {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-secondary);
}

@media (pointer: coarse) {
  .sb-bf-dismiss {
    min-width: var(--space-11);
    min-height: var(--space-11);
  }
}
</style>
