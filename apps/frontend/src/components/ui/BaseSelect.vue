<script setup lang="ts">
import { computed, useId } from 'vue';
import { ChevronDown } from 'lucide-vue-next';

export interface SelectOption {
  readonly value: string;
  readonly label: string;
  readonly disabled?: boolean | undefined;
}

interface Props {
  label?: string | undefined;
  options: readonly SelectOption[];
  placeholder?: string | undefined;
  helper?: string | undefined;
  error?: string | undefined;
  disabled?: boolean | undefined;
  required?: boolean | undefined;
  id?: string | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  label: undefined,
  placeholder: undefined,
  helper: undefined,
  error: undefined,
  disabled: false,
  required: false,
  id: undefined,
});

const model = defineModel<string>({ default: '' });

const generatedId = useId();
const selectId = computed(() => props.id ?? `sb-select-${generatedId}`);
const helperId = computed(() => `${selectId.value}-helper`);
const errorId = computed(() => `${selectId.value}-error`);

const describedBy = computed(() => {
  if (props.error) {
    return errorId.value;
  }
  if (props.helper) {
    return helperId.value;
  }
  return undefined;
});
</script>

<template>
  <div class="sb-field">
    <label v-if="label" :for="selectId" class="sb-field__label">
      {{ label }}
      <span v-if="required" class="sb-field__required" aria-hidden="true">*</span>
    </label>

    <div
      :class="[
        'sb-select-wrap',
        {
          'sb-select-wrap--error': Boolean(error),
          'sb-select-wrap--disabled': disabled,
        },
      ]"
    >
      <select
        :id="selectId"
        v-model="model"
        :disabled="disabled"
        :required="required"
        :aria-invalid="error ? 'true' : undefined"
        :aria-describedby="describedBy"
        class="sb-select"
      >
        <option v-if="placeholder" value="" disabled>{{ placeholder }}</option>
        <option
          v-for="option in options"
          :key="option.value"
          :value="option.value"
          :disabled="option.disabled"
        >
          {{ option.label }}
        </option>
      </select>
      <ChevronDown class="sb-select-wrap__chevron" :size="16" aria-hidden="true" />
    </div>

    <p v-if="error" :id="errorId" class="sb-field__error" role="alert">
      {{ error }}
    </p>
    <p v-else-if="helper" :id="helperId" class="sb-field__helper">
      {{ helper }}
    </p>
  </div>
</template>

<style scoped>
.sb-field {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-field__label {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-field__required {
  color: var(--signal-rest-text);
  margin-left: var(--space-0-5);
}

.sb-select-wrap {
  position: relative;
  display: flex;
  align-items: center;
}

.sb-select {
  appearance: none;
  width: 100%;
  height: 40px;
  padding: 0 36px 0 var(--space-3);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-control);
  border-radius: var(--radius-sm);
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: 0.9375rem;
  cursor: pointer;
  transition:
    var(--transition-colors),
    box-shadow var(--duration-fast) var(--ease-standard);
}

.sb-select:hover:not(:disabled) {
  border-color: var(--text-secondary);
}

.sb-select:focus-visible {
  border-color: var(--border-focus);
  box-shadow: 0 0 0 3px var(--focus-ring-soft);
  outline: none;
}

.sb-select-wrap--error .sb-select {
  border-color: var(--signal-rest);
}

.sb-select-wrap--disabled .sb-select {
  background-color: var(--bg-muted);
  border-color: var(--border-hairline);
  color: var(--text-muted);
  cursor: not-allowed;
}

.sb-select-wrap__chevron {
  position: absolute;
  right: 10px;
  color: var(--text-secondary);
  pointer-events: none;
}

.sb-field__helper {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-field__error {
  margin: 0;
  font-size: var(--text-caption);
  color: var(--signal-rest-text);
}

@media (pointer: coarse) {
  .sb-select {
    height: var(--space-11);
  }
}

@media (min-width: 640px) {
  .sb-select {
    font-size: 0.875rem;
  }
}
</style>
