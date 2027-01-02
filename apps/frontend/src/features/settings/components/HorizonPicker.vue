<script setup lang="ts">
import { computed, useTemplateRef } from 'vue';
import { Check, Download } from 'lucide-vue-next';
import { BaseButton } from '@/components/ui';
import type { BackfillHorizon } from '@/features/dashboard';
import {
  HORIZON_OPTIONS,
  formatChunkPreviewText,
  formatHorizonSpanLabel,
  isHorizonAlreadyCovered,
} from './dataSyncHelpers';

interface Props {
  modelValue: BackfillHorizon;
  earliestSyncedDate: string | null;
  latestSyncedDate?: string | null | undefined;
  providerConnected: boolean;
  disabled?: boolean | undefined;
  busy?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  latestSyncedDate: null,
  disabled: false,
  busy: false,
});

const emit = defineEmits<{
  'update:modelValue': [value: BackfillHorizon];
  start: [horizonDays: BackfillHorizon];
}>();

const optionRefs = useTemplateRef<HTMLButtonElement[]>('radioBtn');

const selectedOption = computed(
  () => HORIZON_OPTIONS.find((opt) => opt.days === props.modelValue) ?? HORIZON_OPTIONS[0],
);

const anchorDate = computed(() => props.latestSyncedDate ?? undefined);

const spanLabel = computed(() => formatHorizonSpanLabel(props.modelValue, anchorDate.value));

const chunkPreview = computed(() => formatChunkPreviewText(props.modelValue));

const isSelectedCovered = computed(() =>
  isHorizonAlreadyCovered(
    props.modelValue,
    props.earliestSyncedDate,
    props.latestSyncedDate ?? undefined,
  ),
);

function selectIndex(nextIdx: number): void {
  const target = HORIZON_OPTIONS[nextIdx];
  if (!target) return;
  emit('update:modelValue', target.days);
  optionRefs.value?.[nextIdx]?.focus();
}

function handleRadioKeydown(event: KeyboardEvent, index: number): void {
  const count = HORIZON_OPTIONS.length;
  if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
    event.preventDefault();
    selectIndex((index + 1) % count);
  } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
    event.preventDefault();
    selectIndex((index - 1 + count) % count);
  } else if (event.key === 'Home') {
    event.preventDefault();
    selectIndex(0);
  } else if (event.key === 'End') {
    event.preventDefault();
    selectIndex(count - 1);
  }
}

function handleStartClick(): void {
  if (props.disabled || !props.providerConnected || isSelectedCovered.value) return;
  emit('start', props.modelValue);
}
</script>

<template>
  <div class="sb-horizon">
    <span id="sb-horizon-label" class="sb-horizon__eyebrow">Historical import horizon</span>

    <div role="radiogroup" aria-labelledby="sb-horizon-label" class="sb-horizon__group">
      <button
        v-for="(opt, idx) in HORIZON_OPTIONS"
        :key="opt.days"
        ref="radioBtn"
        type="button"
        role="radio"
        :aria-checked="modelValue === opt.days"
        :tabindex="modelValue === opt.days ? 0 : -1"
        :disabled="disabled"
        :class="[
          'sb-horizon__opt',
          {
            'sb-horizon__opt--selected': modelValue === opt.days,
            'sb-horizon__opt--default': opt.isDefault,
          },
        ]"
        @click="emit('update:modelValue', opt.days)"
        @keydown="handleRadioKeydown($event, idx)"
      >
        <span class="sb-horizon__opt-label">{{ opt.label }}</span>
        <span
          v-if="opt.isDefault && !isSelectedCovered && modelValue === opt.days"
          class="sb-horizon__opt-tag"
        >
          Current
        </span>
      </button>
    </div>

    <div v-if="selectedOption" class="sb-horizon__preview">
      <div class="sb-horizon__preview-meta">
        <p class="sb-horizon__preview-title">
          <span>{{ selectedOption.label }}</span>
          <span class="sb-horizon__sep" aria-hidden="true">·</span>
          <span class="font-telemetry">{{ spanLabel }}</span>
        </p>
        <p class="sb-horizon__preview-detail">
          <span class="font-telemetry"
            >{{ chunkPreview }} · Approx. {{ selectedOption.approxDuration }}</span
          >
          <span class="sb-horizon__sep" aria-hidden="true">·</span>
          <span>Summary metrics first · FIT streams fetched on demand</span>
        </p>
        <p class="sb-horizon__preview-desc">{{ selectedOption.unlocks }}</p>
      </div>

      <div class="sb-horizon__cta">
        <span v-if="isSelectedCovered" class="sb-horizon__covered">
          <Check :size="14" aria-hidden="true" />
          Already covered
        </span>
        <BaseButton
          v-else-if="providerConnected"
          variant="primary"
          size="sm"
          :loading="busy"
          :disabled="disabled"
          @click="handleStartClick"
        >
          <template #leading>
            <Download :size="14" aria-hidden="true" />
          </template>
          Import {{ selectedOption.label }}
        </BaseButton>
        <span v-else class="sb-horizon__disconnected-note">
          Connect Garmin to start importing
        </span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.sb-horizon {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-horizon__eyebrow {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-horizon__group {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-2);
}

.sb-horizon__opt {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--space-1-5);
  min-height: var(--space-11);
  padding: var(--space-2) var(--space-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background-color: var(--bg-surface);
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 500;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-horizon__opt--default {
  grid-column: 1 / -1;
}

.sb-horizon__opt:hover:not(:disabled) {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-horizon__opt--selected {
  background-color: var(--brand-soft);
  border-color: var(--brand-primary);
  color: var(--brand-text);
  font-weight: 600;
}

.sb-horizon__opt:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.sb-horizon__opt:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
}

.sb-horizon__opt-tag {
  font-size: var(--text-label-caps);
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: var(--brand-text);
  opacity: 0.85;
}

.sb-horizon__preview {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
}

.sb-horizon__preview-meta {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.sb-horizon__preview-title {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1-5);
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-horizon__sep {
  color: var(--text-muted);
}

.sb-horizon__preview-detail {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-secondary);
}

.sb-horizon__preview-desc {
  margin: 2px 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
  line-height: 1.45;
}

.sb-horizon__cta {
  display: flex;
  align-items: center;
  justify-content: flex-end;
}

.sb-horizon__covered {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--signal-ready-text);
}

.sb-horizon__disconnected-note {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

@media (min-width: 640px) {
  .sb-horizon__group {
    grid-template-columns: repeat(5, minmax(0, 1fr));
  }

  .sb-horizon__opt {
    min-height: 38px;
    padding: var(--space-1-5) var(--space-2);
    font-size: var(--text-caption);
  }

  .sb-horizon__opt--default {
    grid-column: auto;
  }

  .sb-horizon__preview {
    flex-direction: row;
    align-items: flex-end;
    justify-content: space-between;
  }

  .sb-horizon__cta {
    flex-shrink: 0;
  }
}
</style>
