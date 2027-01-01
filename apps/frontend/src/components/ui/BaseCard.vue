<script setup lang="ts">
export type CardVariant = 'default' | 'subtle' | 'interactive';
export type CardPadding = 'none' | 'sm' | 'md';
export type CardAccent = 'brand' | 'ready' | 'caution' | 'rest';

interface Props {
  variant?: CardVariant | undefined;
  padding?: CardPadding | undefined;
  accent?: CardAccent | undefined;
  as?: 'section' | 'article' | 'div' | 'button' | undefined;
}

withDefaults(defineProps<Props>(), {
  variant: 'default',
  padding: 'md',
  accent: undefined,
  as: 'section',
});
</script>

<template>
  <component
    :is="as"
    :class="[
      'sb-card',
      `sb-card--${variant}`,
      `sb-card--pad-${padding}`,
      accent ? `sb-card--accent-${accent}` : undefined,
    ]"
  >
    <header v-if="$slots.header" class="sb-card__header">
      <slot name="header" />
    </header>
    <div class="sb-card__body">
      <slot />
    </div>
    <footer v-if="$slots.footer" class="sb-card__footer">
      <slot name="footer" />
    </footer>
  </component>
</template>

<style scoped>
.sb-card {
  display: flex;
  flex-direction: column;
  background-color: var(--bg-surface);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-xs);
  text-align: left;
}

.sb-card--subtle {
  background-color: var(--bg-subtle);
  box-shadow: none;
}

.sb-card--interactive {
  cursor: pointer;
  transition: var(--transition-interactive);
}

.sb-card--interactive:hover {
  border-color: var(--border-strong);
  box-shadow: var(--shadow-sm);
  transform: translateY(-1px);
}

.sb-card--accent-brand {
  border-left: 3px solid var(--brand-primary);
}

.sb-card--accent-ready {
  border-left: 3px solid var(--signal-ready);
}

.sb-card--accent-caution {
  border-left: 3px solid var(--signal-caution);
}

.sb-card--accent-rest {
  border-left: 3px solid var(--signal-rest);
}

.sb-card--pad-none .sb-card__body {
  padding: 0;
}

.sb-card--pad-sm .sb-card__body,
.sb-card--pad-sm .sb-card__header,
.sb-card--pad-sm .sb-card__footer {
  padding: var(--space-4);
}

.sb-card--pad-md .sb-card__body,
.sb-card--pad-md .sb-card__header,
.sb-card--pad-md .sb-card__footer {
  padding: var(--space-5);
}

@media (min-width: 768px) {
  .sb-card--pad-md .sb-card__body,
  .sb-card--pad-md .sb-card__header,
  .sb-card--pad-md .sb-card__footer {
    padding: var(--space-6);
  }
}

.sb-card__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-card__footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  border-top: 1px solid var(--border-hairline);
}
</style>
