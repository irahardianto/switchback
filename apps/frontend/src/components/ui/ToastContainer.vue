<script setup lang="ts">
import { AlertCircle, AlertTriangle, CheckCircle2, Info, X } from 'lucide-vue-next';
import { useToast } from '@/composables/useToast';
import type { ToastItem } from '@/composables/useToast';

const { toasts, dismiss, pause, resume } = useToast();

function handleAction(toast: ToastItem): void {
  toast.onAction?.();
  dismiss(toast.id);
}
</script>

<template>
  <div class="sb-toast-region" role="region" aria-label="Notifications">
    <TransitionGroup name="sb-toast" tag="div" class="sb-toast-stack">
      <div
        v-for="toast in toasts"
        :key="toast.id"
        :class="['sb-toast', `sb-toast--${toast.tone}`]"
        :role="toast.tone === 'error' ? 'alert' : 'status'"
        :aria-live="toast.tone === 'error' ? 'assertive' : 'polite'"
        @mouseenter="pause(toast.id)"
        @mouseleave="resume(toast.id)"
        @focusin="pause(toast.id)"
        @focusout="resume(toast.id)"
      >
        <span class="sb-toast__icon" aria-hidden="true">
          <CheckCircle2 v-if="toast.tone === 'success'" :size="18" />
          <AlertTriangle v-else-if="toast.tone === 'warning'" :size="18" />
          <AlertCircle v-else-if="toast.tone === 'error'" :size="18" />
          <Info v-else :size="18" />
        </span>

        <div class="sb-toast__content">
          <p class="sb-toast__title">{{ toast.title }}</p>
          <p v-if="toast.detail" class="sb-toast__detail">{{ toast.detail }}</p>
          <button
            v-if="toast.actionLabel && toast.onAction"
            type="button"
            class="sb-toast__action"
            @click="handleAction(toast)"
          >
            {{ toast.actionLabel }}
          </button>
        </div>

        <button
          type="button"
          class="sb-toast__dismiss"
          aria-label="Dismiss notification"
          @click="dismiss(toast.id)"
        >
          <X :size="16" aria-hidden="true" />
        </button>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.sb-toast-region {
  position: fixed;
  top: calc(var(--safe-top) + var(--space-3));
  left: var(--space-4);
  right: var(--space-4);
  z-index: var(--z-toast);
  pointer-events: none;
}

.sb-toast-stack {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  align-items: stretch;
}

.sb-toast {
  pointer-events: auto;
  display: flex;
  align-items: flex-start;
  gap: var(--space-3);
  padding: var(--space-3) 14px;
  background-color: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-md);
}

.sb-toast--success {
  border-left: 3px solid var(--signal-ready);
}

.sb-toast--success .sb-toast__icon {
  color: var(--signal-ready);
}

.sb-toast--warning {
  border-left: 3px solid var(--signal-caution);
}

.sb-toast--warning .sb-toast__icon {
  color: var(--signal-caution-text);
}

.sb-toast--error {
  border-left: 3px solid var(--signal-rest);
}

.sb-toast--error .sb-toast__icon {
  color: var(--signal-rest);
}

.sb-toast--info {
  border-left: 3px solid var(--signal-info);
}

.sb-toast--info .sb-toast__icon {
  color: var(--signal-info);
}

.sb-toast__icon {
  display: inline-flex;
  flex-shrink: 0;
  margin-top: 1px;
}

.sb-toast__content {
  flex: 1;
  min-width: 0;
}

.sb-toast__title {
  margin: 0;
  font-size: 0.875rem;
  font-weight: 600;
  color: var(--text-primary);
}

.sb-toast__detail {
  margin: var(--space-0-5) 0 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-toast__action {
  margin-top: var(--space-1-5);
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--brand-primary);
  font-size: var(--text-body-sm);
  font-weight: 600;
  cursor: pointer;
}

.sb-toast__dismiss {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border: 0;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  flex-shrink: 0;
}

.sb-toast__dismiss:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-toast-enter-active {
  animation: toast-in 260ms var(--ease-out-expo) both;
}

.sb-toast-leave-active {
  animation: toast-out 180ms var(--ease-in) both;
}

@media (min-width: 640px) {
  .sb-toast-region {
    top: auto;
    left: auto;
    bottom: var(--space-6);
    right: var(--space-6);
    width: min(360px, calc(100vw - 32px));
  }
}

@media (pointer: coarse) {
  .sb-toast__dismiss {
    width: var(--space-11);
    height: var(--space-11);
    margin: -6px -6px -6px 0;
  }
}
</style>
