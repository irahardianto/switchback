<script setup lang="ts">
import { computed, ref, useId } from 'vue';
import { Eye, EyeOff } from 'lucide-vue-next';

interface Props {
  label?: string | undefined;
  type?: 'text' | 'email' | 'password' | 'search' | 'number' | 'time' | 'date' | 'url' | undefined;
  placeholder?: string | undefined;
  helper?: string | undefined;
  error?: string | undefined;
  disabled?: boolean | undefined;
  required?: boolean | undefined;
  mono?: boolean | undefined;
  revealable?: boolean | undefined;
  autocomplete?: string | undefined;
  id?: string | undefined;
}

defineOptions({ inheritAttrs: false });

const props = withDefaults(defineProps<Props>(), {
  label: undefined,
  type: 'text',
  placeholder: undefined,
  helper: undefined,
  error: undefined,
  disabled: false,
  required: false,
  mono: false,
  revealable: false,
  autocomplete: undefined,
  id: undefined,
});

const model = defineModel<string>({ default: '' });

const generatedId = useId();
const inputId = computed(() => props.id ?? `sb-input-${generatedId}`);
const helperId = computed(() => `${inputId.value}-helper`);
const errorId = computed(() => `${inputId.value}-error`);
const revealed = ref(false);

const effectiveType = computed(() => {
  if (props.type === 'password' && props.revealable && revealed.value) {
    return 'text';
  }
  return props.type;
});

const describedBy = computed(() => {
  if (props.error) {
    return errorId.value;
  }
  if (props.helper) {
    return helperId.value;
  }
  return undefined;
});

function toggleReveal(): void {
  revealed.value = !revealed.value;
}
</script>

<template>
  <div class="sb-field">
    <label v-if="label" :for="inputId" class="sb-field__label">
      {{ label }}
      <span v-if="required" class="sb-field__required" aria-hidden="true">*</span>
    </label>

    <div
      :class="[
        'sb-input-wrap',
        {
          'sb-input-wrap--error': Boolean(error),
          'sb-input-wrap--disabled': disabled,
        },
      ]"
    >
      <span v-if="$slots.prefix" class="sb-input-wrap__affix" aria-hidden="true">
        <slot name="prefix" />
      </span>

      <input
        :id="inputId"
        v-bind="$attrs"
        v-model="model"
        :type="effectiveType"
        :placeholder="placeholder"
        :disabled="disabled"
        :required="required"
        :autocomplete="autocomplete"
        :aria-invalid="error ? 'true' : undefined"
        :aria-describedby="describedBy"
        :class="['sb-input', { 'font-telemetry': mono }]"
      />

      <button
        v-if="type === 'password' && revealable"
        type="button"
        class="sb-input-wrap__reveal"
        :aria-label="revealed ? 'Hide secret value' : 'Show secret value'"
        :aria-pressed="revealed"
        :disabled="disabled"
        @click="toggleReveal"
      >
        <EyeOff v-if="revealed" :size="16" aria-hidden="true" />
        <Eye v-else :size="16" aria-hidden="true" />
      </button>

      <span v-else-if="$slots.suffix" class="sb-input-wrap__affix">
        <slot name="suffix" />
      </span>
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

.sb-input-wrap {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 40px;
  padding: 0 var(--space-3);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-control);
  border-radius: var(--radius-sm);
  transition:
    var(--transition-colors),
    box-shadow var(--duration-fast) var(--ease-standard);
}

.sb-input-wrap:hover:not(.sb-input-wrap--disabled):not(.sb-input-wrap--error) {
  border-color: var(--text-secondary);
}

.sb-input-wrap:focus-within {
  border-color: var(--border-focus);
  box-shadow: 0 0 0 3px var(--focus-ring-soft);
}

.sb-input-wrap--error {
  border-color: var(--signal-rest);
}

.sb-input-wrap--disabled {
  background-color: var(--bg-muted);
  border-color: var(--border-hairline);
  cursor: not-allowed;
}

.sb-input {
  flex: 1;
  min-width: 0;
  height: 100%;
  border: 0;
  background: transparent;
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: 0.9375rem;
  outline: none;
}

.sb-input.font-telemetry {
  font-family: var(--font-mono);
}

.sb-input::placeholder {
  color: var(--text-muted);
}

.sb-input:disabled {
  color: var(--text-muted);
  cursor: not-allowed;
}

.sb-input-wrap__affix {
  display: inline-flex;
  align-items: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.sb-input-wrap__reveal {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border: 0;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
}

.sb-input-wrap__reveal:hover:not(:disabled) {
  background-color: var(--bg-hover);
  color: var(--text-primary);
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
  .sb-input-wrap {
    height: var(--space-11);
  }
}

@media (min-width: 640px) {
  .sb-input {
    font-size: 0.875rem;
  }
}
</style>
