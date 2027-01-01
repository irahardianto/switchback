<script setup lang="ts">
import { computed } from 'vue';

export type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'ready' | 'caution';
export type ButtonSize = 'sm' | 'md' | 'lg';

interface Props {
  variant?: ButtonVariant | undefined;
  size?: ButtonSize | undefined;
  type?: 'button' | 'submit' | 'reset' | undefined;
  loading?: boolean | undefined;
  disabled?: boolean | undefined;
  fullWidth?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  variant: 'primary',
  size: 'md',
  type: 'button',
  loading: false,
  disabled: false,
  fullWidth: false,
});

const isDisabled = computed(() => props.disabled || props.loading);
</script>

<template>
  <button
    :type="type"
    :disabled="isDisabled"
    :aria-busy="loading ? 'true' : undefined"
    :class="[
      'sb-btn',
      `sb-btn--${variant}`,
      `sb-btn--${size}`,
      { 'sb-btn--full': fullWidth, 'sb-btn--loading': loading },
    ]"
  >
    <span v-if="loading" class="spinner sb-btn__spinner" aria-hidden="true" />
    <span v-else-if="$slots.leading" class="sb-btn__icon" aria-hidden="true">
      <slot name="leading" />
    </span>
    <span class="sb-btn__label"><slot /></span>
    <span v-if="$slots.trailing && !loading" class="sb-btn__icon" aria-hidden="true">
      <slot name="trailing" />
    </span>
  </button>
</template>

<style scoped>
.sb-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--space-2);
  font-family: var(--font-body);
  font-weight: 600;
  white-space: nowrap;
  cursor: pointer;
  border: 1px solid transparent;
  transition: var(--transition-interactive);
  position: relative;
  text-decoration: none;
}

.sb-btn:disabled {
  opacity: 0.48;
  cursor: not-allowed;
  pointer-events: none;
}

.sb-btn--full {
  width: 100%;
}

.sb-btn--sm {
  height: 32px;
  padding: 0 var(--space-3);
  font-size: var(--text-body-sm);
  border-radius: var(--radius-sm);
}

.sb-btn--md {
  height: 40px;
  padding: 0 var(--space-4);
  font-size: 0.875rem;
  border-radius: var(--radius-md);
}

.sb-btn--lg {
  height: 46px;
  padding: 0 var(--space-5);
  font-size: var(--text-body);
  border-radius: var(--radius-md);
}

@media (pointer: coarse) {
  .sb-btn--sm,
  .sb-btn--md {
    min-height: var(--space-11);
  }
}

.sb-btn--primary {
  background-color: var(--brand-primary);
  color: var(--text-on-brand);
}

.sb-btn--primary:hover:not(:disabled) {
  background-color: var(--brand-hover);
  transform: translateY(-1px);
  box-shadow: var(--shadow-sm);
}

.sb-btn--primary:active:not(:disabled) {
  background-color: var(--brand-active);
  transform: translateY(0);
}

.sb-btn--secondary {
  background-color: var(--bg-surface);
  color: var(--text-primary);
  border-color: var(--border-strong);
}

.sb-btn--secondary:hover:not(:disabled) {
  background-color: var(--bg-hover);
  border-color: var(--border-control);
}

.sb-btn--secondary:active:not(:disabled) {
  background-color: var(--bg-active);
}

.sb-btn--ghost {
  background-color: transparent;
  color: var(--text-secondary);
}

.sb-btn--ghost:hover:not(:disabled) {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-btn--ghost:active:not(:disabled) {
  background-color: var(--bg-active);
}

.sb-btn--danger {
  background-color: var(--signal-rest);
  color: var(--text-on-signal);
}

.sb-btn--danger:hover:not(:disabled) {
  background-color: var(--signal-rest-hover);
}

.sb-btn--danger:active:not(:disabled) {
  background-color: var(--signal-rest-hover);
  transform: scale(0.99);
}

.sb-btn--ready {
  background-color: var(--signal-ready);
  color: var(--text-on-signal);
}

.sb-btn--ready:hover:not(:disabled) {
  background-color: var(--signal-ready-hover);
}

.sb-btn--ready:active:not(:disabled) {
  transform: scale(0.99);
}

.sb-btn--caution {
  background-color: var(--signal-caution);
  color: var(--text-on-caution);
}

.sb-btn--caution:hover:not(:disabled) {
  background-color: var(--signal-caution-hover);
}

.sb-btn--caution:active:not(:disabled) {
  transform: scale(0.99);
}

.sb-btn__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  flex-shrink: 0;
}

.sb-btn__icon :deep(svg) {
  width: 16px;
  height: 16px;
}

.sb-btn__spinner {
  flex-shrink: 0;
}
</style>
