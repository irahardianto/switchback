<script setup lang="ts">
import { computed } from 'vue';
import { Menu, Monitor, Moon, PanelRightClose, PanelRightOpen, Sun } from 'lucide-vue-next';
import { useTheme } from '@/composables/useTheme';
import { BaseButton } from '@/components/ui';

interface Props {
  title: string;
  coachOpen?: boolean | undefined;
  menuOpen?: boolean | undefined;
}

withDefaults(defineProps<Props>(), {
  coachOpen: false,
  menuOpen: false,
});

const emit = defineEmits<{
  openMenu: [];
  toggleCoach: [];
}>();

const { themeMode, cycleTheme } = useTheme();

const themeLabel = computed(() => {
  if (themeMode.value === 'dark') return 'Theme: Dark (switch to System)';
  if (themeMode.value === 'system') return 'Theme: System (switch to Light)';
  return 'Theme: Light (switch to Dark)';
});
</script>

<template>
  <header class="sb-topbar">
    <div class="sb-topbar__left">
      <button
        type="button"
        class="sb-topbar__menu-btn"
        aria-label="Open navigation menu"
        :aria-expanded="menuOpen"
        aria-controls="switchback-side-nav"
        @click="emit('openMenu')"
      >
        <Menu :size="20" aria-hidden="true" />
      </button>
      <div class="sb-topbar__title-wrap">
        <span class="sb-topbar__title">{{ title }}</span>
      </div>
    </div>

    <div class="sb-topbar__actions">
      <div v-if="$slots.sync" class="sb-topbar__sync">
        <slot name="sync" />
      </div>

      <button
        type="button"
        class="sb-topbar__icon-btn"
        :aria-label="themeLabel"
        :title="themeLabel"
        @click="cycleTheme"
      >
        <Sun v-if="themeMode === 'light'" :size="18" aria-hidden="true" />
        <Moon v-else-if="themeMode === 'dark'" :size="18" aria-hidden="true" />
        <Monitor v-else :size="18" aria-hidden="true" />
      </button>

      <BaseButton
        variant="secondary"
        size="sm"
        :aria-label="coachOpen ? 'Close AI Coach' : 'Open AI Coach'"
        :aria-expanded="coachOpen"
        aria-controls="switchback-coach-drawer"
        @click="emit('toggleCoach')"
      >
        <template #leading>
          <PanelRightClose v-if="coachOpen" :size="16" aria-hidden="true" />
          <PanelRightOpen v-else :size="16" aria-hidden="true" />
        </template>
        <span class="sb-topbar__coach-label">Coach</span>
        <kbd class="sb-topbar__kbd">⌘K</kbd>
      </BaseButton>
    </div>
  </header>
</template>

<style scoped>
.sb-topbar {
  position: sticky;
  top: 0;
  z-index: var(--z-sticky);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  height: var(--topbar-height);
  padding: 0 var(--space-4);
  background-color: var(--bg-surface);
  border-bottom: 1px solid var(--border-hairline);
  flex-shrink: 0;
}

.sb-topbar__left {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
}

.sb-topbar__menu-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: var(--space-11);
  height: var(--space-11);
  margin-left: -8px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-primary);
  cursor: pointer;
}

.sb-topbar__menu-btn:hover {
  background-color: var(--bg-hover);
}

.sb-topbar__title-wrap {
  min-width: 0;
}

.sb-topbar__title {
  display: block;
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-topbar__actions {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  flex-shrink: 0;
}

.sb-topbar__sync {
  display: none;
  align-items: center;
}

.sb-topbar__icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-topbar__icon-btn:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-topbar__coach-label {
  display: none;
}

.sb-topbar__kbd {
  display: none;
  padding: 1px 5px;
  border-radius: var(--radius-xs);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
  font-family: var(--font-mono);
  font-size: 0.6875rem;
  color: var(--text-muted);
}

@media (pointer: coarse), (max-width: 767px) {
  .sb-topbar__icon-btn {
    min-width: var(--space-11);
    min-height: var(--space-11);
  }

  .sb-topbar__actions :deep(.sb-btn) {
    min-width: var(--space-11);
    min-height: var(--space-11);
  }
}

@media (min-width: 640px) {
  .sb-topbar__sync {
    display: inline-flex;
  }

  .sb-topbar__coach-label {
    display: inline;
  }
}

@media (min-width: 768px) {
  .sb-topbar {
    padding: 0 var(--space-6);
  }

  .sb-topbar__menu-btn {
    display: none;
  }
}

@media (min-width: 1024px) {
  .sb-topbar {
    padding: 0 var(--space-8);
  }

  .sb-topbar__kbd {
    display: inline-block;
  }
}
</style>
