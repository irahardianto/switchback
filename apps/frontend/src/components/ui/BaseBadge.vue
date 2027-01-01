<script setup lang="ts">
export type BadgeTone =
  'neutral' | 'brand' | 'ready' | 'caution' | 'rest' | 'info' | 'primary-plan' | 'supporting-plan';

interface Props {
  tone?: BadgeTone | undefined;
  dot?: boolean | undefined;
  pulse?: boolean | undefined;
}

withDefaults(defineProps<Props>(), {
  tone: 'neutral',
  dot: false,
  pulse: false,
});
</script>

<template>
  <span :class="['sb-badge', `sb-badge--${tone}`]">
    <span
      v-if="dot"
      :class="['sb-badge__dot', { 'proposal-dot sb-badge__dot--pulse': pulse }]"
      aria-hidden="true"
    />
    <slot />
  </span>
</template>

<style scoped>
.sb-badge {
  display: inline-flex;
  align-items: center;
  height: 22px;
  padding: 0 var(--space-2);
  gap: 5px;
  border-radius: var(--radius-pill);
  border: 1px solid transparent;
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.02em;
  line-height: 1;
  white-space: nowrap;
}

.sb-badge__dot {
  position: relative;
  width: 6px;
  height: 6px;
  border-radius: var(--radius-pill);
  flex-shrink: 0;
}

.sb-badge__dot--pulse::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: var(--radius-pill);
  background-color: currentColor;
  animation: proposal-pulse-ring 2.4s var(--ease-out-expo) infinite;
}

.sb-badge--neutral {
  background-color: var(--bg-muted);
  color: var(--text-secondary);
  border-color: var(--border-hairline);
}

.sb-badge--neutral .sb-badge__dot {
  background-color: var(--text-muted);
  color: var(--text-muted);
}

.sb-badge--brand {
  background-color: var(--brand-soft);
  color: var(--brand-text);
}

.sb-badge--brand .sb-badge__dot {
  background-color: var(--brand-primary);
  color: var(--brand-primary);
}

.sb-badge--ready {
  background-color: var(--signal-ready-soft);
  color: var(--signal-ready-text);
}

.sb-badge--ready .sb-badge__dot {
  background-color: var(--signal-ready);
  color: var(--signal-ready);
}

/* Always pair --signal-caution-soft with --signal-caution-text (AA >= 5.65:1). */
.sb-badge--caution {
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
}

.sb-badge--caution .sb-badge__dot {
  background-color: var(--signal-caution);
  color: var(--signal-caution);
}

.sb-badge--rest {
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
}

.sb-badge--rest .sb-badge__dot {
  background-color: var(--signal-rest);
  color: var(--signal-rest);
}

.sb-badge--info {
  background-color: var(--signal-info-soft);
  color: var(--signal-info-text);
}

.sb-badge--info .sb-badge__dot {
  background-color: var(--signal-info);
  color: var(--signal-info);
}

.sb-badge--primary-plan {
  background-color: var(--brand-soft);
  color: var(--brand-text);
  border-color: var(--brand-primary);
}

.sb-badge--primary-plan .sb-badge__dot {
  background-color: var(--brand-primary);
  color: var(--brand-primary);
}

.sb-badge--supporting-plan {
  background-color: var(--bg-subtle);
  color: var(--text-secondary);
  border-color: var(--border-strong);
}

.sb-badge--supporting-plan .sb-badge__dot {
  background-color: transparent;
  border: 1.5px solid var(--text-secondary);
}
</style>
