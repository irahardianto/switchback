<script setup lang="ts">
import { computed, useId } from 'vue';

interface Props {
  label: string;
  description?: string | undefined;
  disabled?: boolean | undefined;
  id?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  description: undefined,
  disabled: false,
  id: undefined,
});

const model = defineModel<boolean>({ default: false });

const generatedId = useId();
const labelId = computed(() => `${props.id ?? `sb-toggle-${generatedId}`}-label`);
const descId = computed(() => `${props.id ?? `sb-toggle-${generatedId}`}-desc`);

function toggle(): void {
  if (props.disabled) {
    return;
  }
  model.value = !model.value;
}
</script>

<template>
  <div :class="['sb-toggle-row', { 'sb-toggle-row--disabled': disabled }]">
    <div class="sb-toggle-row__text">
      <span :id="labelId" class="sb-toggle-row__label">{{ label }}</span>
      <span v-if="description" :id="descId" class="sb-toggle-row__desc">{{ description }}</span>
    </div>

    <button
      :id="id"
      type="button"
      role="switch"
      :aria-checked="model"
      :aria-labelledby="labelId"
      :aria-describedby="description ? descId : undefined"
      :disabled="disabled"
      :class="['sb-toggle', { 'sb-toggle--on': model }]"
      @click="toggle"
    >
      <span class="sb-toggle__track">
        <span class="sb-toggle__thumb" />
      </span>
    </button>
  </div>
</template>

<style scoped>
.sb-toggle-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-4);
}

.sb-toggle-row--disabled {
  opacity: 0.6;
}

.sb-toggle-row__text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.sb-toggle-row__label {
  font-size: 0.875rem;
  font-weight: 500;
  color: var(--text-primary);
}

.sb-toggle-row__desc {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-toggle {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 10px 0;
  border: 0;
  background: transparent;
  cursor: pointer;
  flex-shrink: 0;
  border-radius: var(--radius-pill);
}

.sb-toggle:disabled {
  cursor: not-allowed;
}

.sb-toggle__track {
  position: relative;
  display: inline-flex;
  align-items: center;
  width: 44px;
  height: 24px;
  border-radius: var(--radius-pill);
  background-color: var(--bg-muted);
  border: 1px solid var(--border-control);
  transition: var(--transition-colors);
}

.sb-toggle--on .sb-toggle__track {
  background-color: var(--brand-primary);
  border-color: transparent;
}

.sb-toggle__thumb {
  width: 18px;
  height: 18px;
  border-radius: var(--radius-pill);
  background-color: var(--bg-surface);
  box-shadow: var(--shadow-xs);
  transform: translateX(2px);
  transition: transform var(--duration-normal) var(--ease-out-expo);
}

.sb-toggle--on .sb-toggle__thumb {
  background-color: var(--text-on-brand);
  transform: translateX(22px);
}
</style>
