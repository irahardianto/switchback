<script setup lang="ts">
import { computed } from 'vue';
import { ArrowDown, ArrowUp, Minus } from 'lucide-vue-next';

export type MetricSize = 'hero' | 'metric' | 'compact';
export type MetricDeltaTone = 'neutral' | 'ready' | 'caution' | 'rest';
export type MetricDeltaDirection = 'up' | 'down' | 'flat';

interface Props {
  label: string;
  value: string | number;
  unit?: string | undefined;
  size?: MetricSize | undefined;
  delta?: string | undefined;
  deltaTone?: MetricDeltaTone | undefined;
  deltaDirection?: MetricDeltaDirection | undefined;
  baselineNote?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  unit: undefined,
  size: 'metric',
  delta: undefined,
  deltaTone: 'neutral',
  deltaDirection: 'flat',
  baselineNote: undefined,
});

const valueClass = computed(() => [
  'font-telemetry',
  'sb-metric__value',
  `sb-metric__value--${props.size}`,
]);
</script>

<template>
  <div class="sb-metric">
    <div class="sb-metric__main">
      <div class="sb-metric__label-row">
        <span class="sb-metric__label">{{ label }}</span>
        <slot name="label-info" />
      </div>

      <div class="sb-metric__row">
        <span :class="valueClass">{{ value }}</span>
        <span v-if="unit" class="sb-metric__unit">{{ unit }}</span>
      </div>

      <div v-if="delta || baselineNote" class="sb-metric__footer">
        <span
          v-if="delta"
          :class="['font-telemetry', 'sb-metric__delta', `sb-metric__delta--${deltaTone}`]"
        >
          <ArrowUp v-if="deltaDirection === 'up'" :size="12" aria-hidden="true" />
          <ArrowDown v-else-if="deltaDirection === 'down'" :size="12" aria-hidden="true" />
          <Minus v-else :size="12" aria-hidden="true" />
          {{ delta }}
        </span>
        <span v-if="baselineNote" class="sb-metric__note">
          <span>{{ baselineNote }}</span>
          <slot name="note-info" />
        </span>
      </div>
    </div>

    <div v-if="$slots.sparkline" class="sb-metric__spark">
      <slot name="sparkline" />
    </div>
  </div>
</template>

<style scoped>
.sb-metric {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: var(--space-3);
}

.sb-metric__main {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  min-width: 0;
}

.sb-metric__label-row {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  min-width: 0;
}

.sb-metric__label {
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-metric__row {
  display: flex;
  align-items: baseline;
  gap: var(--space-1);
}

.sb-metric__value {
  font-weight: 600;
  color: var(--text-primary);
  line-height: 1.15;
}

.sb-metric__value--hero {
  font-size: var(--text-mono-hero);
  letter-spacing: -0.03em;
}

.sb-metric__value--metric {
  font-size: var(--text-mono-metric);
  letter-spacing: -0.02em;
}

.sb-metric__value--compact {
  font-size: 1rem;
  letter-spacing: -0.01em;
}

.sb-metric__unit {
  font-family: var(--font-body);
  font-size: var(--text-caption);
  font-weight: 500;
  color: var(--text-muted);
}

.sb-metric__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1-5);
  margin-top: var(--space-0-5);
}

.sb-metric__delta {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 2px 6px;
  border-radius: var(--radius-pill);
  font-size: 0.6875rem;
  font-weight: 600;
}

.sb-metric__delta--neutral {
  background-color: var(--bg-muted);
  color: var(--text-secondary);
}

.sb-metric__delta--ready {
  background-color: var(--signal-ready-soft);
  color: var(--signal-ready-text);
}

.sb-metric__delta--caution {
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
}

.sb-metric__delta--rest {
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
}

.sb-metric__note {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-metric__spark {
  flex-shrink: 0;
  width: 72px;
}
</style>
