<script setup lang="ts">
import { nextTick, onUnmounted, watch } from 'vue';
import { MessageSquare, X } from 'lucide-vue-next';

interface Props {
  title?: string | undefined;
  flush?: boolean | undefined;
}

withDefaults(defineProps<Props>(), {
  title: 'AI Coach',
  flush: false,
});

const open = defineModel<boolean>({ required: true });

let previouslyFocused: HTMLElement | null = null;

function restoreFocus(): void {
  const target = previouslyFocused;
  previouslyFocused = null;
  if (target?.isConnected) {
    target.focus({ preventScroll: true });
  }
}

function close(): void {
  open.value = false;
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && open.value) {
    event.preventDefault();
    event.stopPropagation();
    close();
  }
}

watch(
  open,
  async (isOpen, wasOpen) => {
    if (typeof document === 'undefined') return;
    if (isOpen) {
      if (document.activeElement instanceof HTMLElement) {
        previouslyFocused = document.activeElement;
      }
      document.addEventListener('keydown', onKeydown);
    } else {
      document.removeEventListener('keydown', onKeydown);
      if (wasOpen) {
        await nextTick();
        restoreFocus();
      }
    }
  },
  { immediate: true },
);

onUnmounted(() => {
  if (typeof document !== 'undefined') {
    document.removeEventListener('keydown', onKeydown);
  }
  previouslyFocused = null;
});
</script>

<template>
  <div v-if="open" class="sb-coach-backdrop" aria-hidden="true" @click="close" />

  <aside
    v-if="open"
    id="switchback-coach-drawer"
    :class="['sb-coach-drawer', { 'sb-coach-drawer--flush': flush }]"
    role="complementary"
    :aria-label="title"
  >
    <header class="sb-coach-drawer__header">
      <div class="sb-coach-drawer__title-group">
        <MessageSquare :size="18" class="sb-coach-drawer__icon" aria-hidden="true" />
        <h2 class="sb-coach-drawer__title">{{ title }}</h2>
      </div>
      <button
        type="button"
        class="sb-coach-drawer__close"
        aria-label="Close AI Coach drawer"
        @click="close"
      >
        <X :size="18" aria-hidden="true" />
      </button>
    </header>

    <div :class="['sb-coach-drawer__body', { 'sb-coach-drawer__body--flush': flush }]">
      <slot>
        <div class="sb-coach-drawer__placeholder">
          <p class="sb-coach-drawer__placeholder-title">Coach Drawer Ready</p>
          <p class="sb-coach-drawer__placeholder-desc">
            Ask about readiness trends, plan adjustments, or workout pacing.
          </p>
        </div>
      </slot>
    </div>
  </aside>
</template>

<style scoped>
.sb-coach-backdrop {
  position: fixed;
  inset: 0;
  z-index: var(--z-drawer-backdrop);
  background-color: var(--bg-backdrop);
}

.sb-coach-drawer {
  position: fixed;
  top: 0;
  right: 0;
  z-index: var(--z-drawer);
  display: flex;
  flex-direction: column;
  width: 100vw;
  height: 100svh;
  height: 100dvh;
  background-color: var(--bg-elevated);
  border-left: 1px solid var(--border-hairline);
  box-shadow: var(--shadow-drawer);
  animation: panel-slide-in var(--duration-moderate) var(--ease-out-expo) both;
  padding-top: var(--safe-top);
  padding-bottom: var(--safe-bottom);
}

.sb-coach-drawer--flush {
  padding-bottom: 0;
}

.sb-coach-drawer__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  height: var(--topbar-height);
  padding: 0 var(--space-4);
  border-bottom: 1px solid var(--border-hairline);
  flex-shrink: 0;
}

.sb-coach-drawer__title-group {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-coach-drawer__icon {
  color: var(--brand-primary);
}

.sb-coach-drawer__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-coach-drawer__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: var(--space-11);
  height: var(--space-11);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
}

.sb-coach-drawer__close:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-coach-drawer__body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: var(--space-4);
}

.sb-coach-drawer__body--flush {
  display: flex;
  flex-direction: column;
  overflow: hidden;
  padding: 0;
}

.sb-coach-drawer__placeholder {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding: var(--space-5);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-coach-drawer__placeholder-title {
  margin: 0;
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-coach-drawer__placeholder-desc {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

@media (min-width: 1280px) {
  .sb-coach-backdrop {
    display: none;
  }

  .sb-coach-drawer {
    position: sticky;
    top: 0;
    width: var(--coach-drawer-width);
    height: 100svh;
    height: 100dvh;
    flex-shrink: 0;
    z-index: var(--z-raised);
  }
}
</style>
