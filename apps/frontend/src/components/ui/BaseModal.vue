<script setup lang="ts">
import { computed, nextTick, onUnmounted, useId, useTemplateRef, watch } from 'vue';
import { X } from 'lucide-vue-next';

export type ModalSize = 'sm' | 'md' | 'lg';

interface Props {
  title: string;
  size?: ModalSize | undefined;
  closeOnBackdrop?: boolean | undefined;
  showClose?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  size: 'md',
  closeOnBackdrop: true,
  showClose: true,
});

const emit = defineEmits<{
  close: [];
}>();

const open = defineModel<boolean>({ required: true });

const dialogEl = useTemplateRef<HTMLElement>('dialogEl');
const titleId = `sb-modal-title-${useId()}`;
let previouslyFocused: HTMLElement | null = null;

const widthVar = computed(() => {
  if (props.size === 'sm') return '420px';
  if (props.size === 'lg') return '720px';
  return '540px';
});

function closeModal(): void {
  open.value = false;
  emit('close');
}

function onBackdropClick(): void {
  if (props.closeOnBackdrop) {
    closeModal();
  }
}

function getFocusableElements(): HTMLElement[] {
  const root = dialogEl.value;
  if (!root) return [];
  const selectors = [
    'a[href]',
    'button:not([disabled])',
    'input:not([disabled])',
    'select:not([disabled])',
    'textarea:not([disabled])',
    '[tabindex]:not([tabindex="-1"])',
  ].join(',');
  return Array.from(root.querySelectorAll<HTMLElement>(selectors));
}

function onKeydown(event: KeyboardEvent): void {
  if (!open.value) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    closeModal();
    return;
  }
  if (event.key !== 'Tab') return;

  const focusable = getFocusableElements();
  if (focusable.length === 0) {
    event.preventDefault();
    dialogEl.value?.focus();
    return;
  }

  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  const active = document.activeElement;

  if (event.shiftKey && (active === first || active === dialogEl.value)) {
    event.preventDefault();
    last?.focus();
  } else if (!event.shiftKey && active === last) {
    event.preventDefault();
    first?.focus();
  }
}

function lockScroll(locked: boolean): void {
  if (typeof document === 'undefined') return;
  document.body.style.overflow = locked ? 'hidden' : '';
}

watch(
  open,
  async (isOpen) => {
    if (isOpen) {
      previouslyFocused =
        document.activeElement instanceof HTMLElement ? document.activeElement : null;
      lockScroll(true);
      document.addEventListener('keydown', onKeydown);
      await nextTick();
      const focusable = getFocusableElements();
      (focusable[0] ?? dialogEl.value)?.focus();
    } else {
      lockScroll(false);
      document.removeEventListener('keydown', onKeydown);
      previouslyFocused?.focus();
      previouslyFocused = null;
    }
  },
  { immediate: true },
);

onUnmounted(() => {
  lockScroll(false);
  document.removeEventListener('keydown', onKeydown);
});
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="sb-modal-overlay" @click.self="onBackdropClick">
      <div
        ref="dialogEl"
        role="dialog"
        aria-modal="true"
        :aria-labelledby="titleId"
        tabindex="-1"
        class="sb-modal"
        :style="{ '--modal-width': widthVar }"
      >
        <div class="sb-modal__handle" aria-hidden="true" />
        <header class="sb-modal__header">
          <h2 :id="titleId" class="sb-modal__title">{{ title }}</h2>
          <button
            v-if="showClose"
            type="button"
            class="sb-modal__close"
            aria-label="Close dialog"
            @click="closeModal"
          >
            <X :size="18" aria-hidden="true" />
          </button>
        </header>

        <div class="sb-modal__body">
          <slot />
        </div>

        <footer v-if="$slots.footer" class="sb-modal__footer">
          <slot name="footer" />
        </footer>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.sb-modal-overlay {
  position: fixed;
  inset: 0;
  z-index: var(--z-overlay);
  display: flex;
  align-items: flex-end;
  justify-content: center;
  background-color: var(--bg-backdrop);
}

.sb-modal {
  position: relative;
  z-index: var(--z-modal);
  display: flex;
  flex-direction: column;
  width: 100%;
  max-height: 90svh;
  padding-bottom: var(--safe-bottom);
  background-color: var(--bg-elevated);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-xl) var(--radius-xl) 0 0;
  box-shadow: var(--shadow-lg);
  animation: fade-rise var(--duration-moderate) var(--ease-out-expo) both;
  outline: none;
}

.sb-modal__handle {
  width: 36px;
  height: 4px;
  margin: var(--space-2) auto 0;
  border-radius: var(--radius-pill);
  background-color: var(--border-strong);
}

.sb-modal__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  padding: var(--space-4) var(--space-5);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-modal__title {
  font-family: var(--font-display);
  font-size: var(--text-h2);
  font-weight: 600;
  line-height: 1.28;
  letter-spacing: -0.015em;
  color: var(--text-primary);
}

.sb-modal__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 40px;
  height: 40px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-modal__close:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-modal__body {
  padding: var(--space-5);
  overflow-y: auto;
  overscroll-behavior: contain;
}

.sb-modal__footer {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: var(--space-2);
  padding: var(--space-4) var(--space-5);
  border-top: 1px solid var(--border-hairline);
}

@media (min-width: 640px) {
  .sb-modal-overlay {
    align-items: center;
    padding: var(--space-4);
  }

  .sb-modal {
    width: min(var(--modal-width, 540px), calc(100vw - 32px));
    max-height: min(85dvh, 780px);
    padding-bottom: 0;
    border-radius: var(--radius-lg);
  }

  .sb-modal__handle {
    display: none;
  }
}

@media (pointer: coarse) {
  .sb-modal__close {
    width: var(--space-11);
    height: var(--space-11);
  }
}
</style>
