<script setup lang="ts">
import { computed, nextTick, onMounted, useId, useTemplateRef, watch } from 'vue';
import { ArrowUp, Square } from 'lucide-vue-next';
import { BaseButton } from '@/components/ui';

interface Props {
  streaming?: boolean | undefined;
  disabled?: boolean | undefined;
  showQuickPrompts?: boolean | undefined;
  quickPrompts?: readonly string[] | undefined;
  placeholder?: string | undefined;
  safeBottom?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  streaming: false,
  disabled: false,
  showQuickPrompts: false,
  quickPrompts: () => [
    'Why is my HRV dipping?',
    "Swap today's threshold for easy Z2",
    'Glute activation cues before running',
    'Adjust this week for travel',
  ],
  placeholder: 'Ask Coach about training…',
  safeBottom: false,
});

const emit = defineEmits<{
  send: [content: string];
  stop: [];
}>();

const modelValue = defineModel<string>({ default: '' });

const textareaId = `coach-composer-textarea-${useId()}`;
const textareaEl = useTemplateRef<HTMLTextAreaElement>('composerInput');

const MAX_LENGTH = 4000;
const MIN_TEXTAREA_HEIGHT = 40;
const MAX_TEXTAREA_HEIGHT = 160;
const trimmedLength = computed(() => modelValue.value.trim().length);
const canSend = computed(() => !props.streaming && !props.disabled && trimmedLength.value > 0);
const showCharCount = computed(() => modelValue.value.length >= 3200);

function resizeTextarea(): void {
  const el = textareaEl.value;
  if (!el) return;
  el.style.height = 'auto';
  const clamped = Math.min(el.scrollHeight, MAX_TEXTAREA_HEIGHT);
  el.style.height = `${Math.max(MIN_TEXTAREA_HEIGHT, clamped)}px`;
  el.style.overflowY = el.scrollHeight > MAX_TEXTAREA_HEIGHT ? 'auto' : 'hidden';
}

onMounted(() => {
  if (modelValue.value.length > 0) {
    resizeTextarea();
  }
});

watch(modelValue, async () => {
  await nextTick();
  resizeTextarea();
});

function handleSubmit(): void {
  if (!canSend.value) return;
  const content = modelValue.value.trim();
  if (!content) return;
  emit('send', content);
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    handleSubmit();
  }
}

function handleQuickPrompt(prompt: string): void {
  if (props.streaming || props.disabled) return;
  emit('send', prompt);
}

function focus(): void {
  textareaEl.value?.focus({ preventScroll: true });
}

defineExpose({ focus });
</script>

<template>
  <div :class="['sb-composer', { 'sb-composer--safe-bottom': safeBottom }]">
    <div v-if="showQuickPrompts && quickPrompts.length > 0" class="sb-composer__chips">
      <button
        v-for="prompt in quickPrompts"
        :key="prompt"
        type="button"
        class="sb-composer__chip"
        :disabled="streaming || disabled"
        @click="handleQuickPrompt(prompt)"
      >
        {{ prompt }}
      </button>
    </div>

    <form class="sb-composer__form" @submit.prevent="handleSubmit">
      <label class="sb-composer__sr-only" :for="textareaId"> Message Switchback Coach </label>
      <textarea
        :id="textareaId"
        ref="composerInput"
        v-model="modelValue"
        class="sb-composer__input"
        rows="1"
        :maxlength="MAX_LENGTH"
        :placeholder="placeholder"
        :disabled="disabled"
        @keydown="handleKeydown"
      />

      <div class="sb-composer__actions">
        <span v-if="showCharCount" class="font-telemetry sb-composer__count">
          {{ modelValue.length }}/{{ MAX_LENGTH }}
        </span>

        <BaseButton
          v-if="streaming"
          variant="secondary"
          size="sm"
          aria-label="Stop generating"
          @click="emit('stop')"
        >
          <template #leading>
            <Square :size="13" aria-hidden="true" />
          </template>
          Stop
        </BaseButton>

        <BaseButton
          v-else
          type="submit"
          variant="primary"
          size="sm"
          :disabled="!canSend"
          aria-label="Send message"
        >
          <template #leading>
            <ArrowUp :size="15" aria-hidden="true" />
          </template>
          Send
        </BaseButton>
      </div>
    </form>

    <p class="sb-composer__hint">
      Press <kbd class="sb-composer__kbd">Enter</kbd> to send ·
      <kbd class="sb-composer__kbd">Shift+Enter</kbd> for newline
    </p>
  </div>
</template>

<style scoped>
.sb-composer {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
  padding: var(--space-2) var(--space-3);
  background-color: var(--bg-surface);
  border-top: 1px solid var(--border-hairline);
  flex-shrink: 0;
}

.sb-composer--safe-bottom {
  padding-bottom: max(var(--space-2-5), var(--safe-bottom));
}

.sb-composer__chips {
  display: flex;
  flex-wrap: nowrap;
  gap: var(--space-1-5);
  overflow-x: auto;
  padding-bottom: 2px;
  scrollbar-width: none;
}

.sb-composer__chips::-webkit-scrollbar {
  display: none;
}

.sb-composer__chip {
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
  min-height: 32px;
  padding: var(--space-1) var(--space-3);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-strong);
  background-color: var(--bg-subtle);
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-caption);
  font-weight: 500;
  cursor: pointer;
  transition: var(--transition-colors);
  text-align: left;
  white-space: nowrap;
}

.sb-composer__chip:hover:not(:disabled) {
  background-color: var(--brand-soft);
  border-color: var(--brand-primary);
  color: var(--brand-text);
}

.sb-composer__chip:disabled {
  opacity: 0.48;
  cursor: not-allowed;
}

.sb-composer__form {
  display: flex;
  align-items: flex-end;
  gap: var(--space-2);
  padding: var(--space-1-5) var(--space-2);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-control);
  border-radius: var(--radius-md);
  transition: var(--transition-colors);
}

.sb-composer__form:focus-within {
  border-color: var(--border-focus);
  box-shadow: 0 0 0 3px var(--focus-ring-soft);
}

.sb-composer__sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

.sb-composer__input {
  flex: 1;
  min-width: 0;
  height: 40px;
  min-height: 40px;
  max-height: 160px;
  overflow-y: hidden;
  padding: 8px var(--space-1);
  border: 0;
  background: transparent;
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: 1rem;
  line-height: 1.45;
  resize: none;
  outline: none;
}

.sb-composer__input::placeholder {
  color: var(--text-muted);
}

.sb-composer__actions {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  flex-shrink: 0;
  padding-bottom: 2px;
}

.sb-composer__count {
  font-size: 0.6875rem;
  color: var(--text-muted);
}

.sb-composer__hint {
  display: none;
  margin: 0;
  font-size: 0.6875rem;
  color: var(--text-muted);
}

.sb-composer__kbd {
  padding: 1px 4px;
  border-radius: var(--radius-xs);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
  font-family: var(--font-mono);
  font-size: 0.6875rem;
}

@media (min-width: 640px) {
  .sb-composer__chips {
    flex-wrap: wrap;
    overflow-x: visible;
    padding-bottom: 0;
  }

  .sb-composer__chip {
    white-space: normal;
  }
}

@media (min-width: 768px) {
  .sb-composer {
    gap: var(--space-2);
    padding: var(--space-2-5) var(--space-4);
  }

  .sb-composer__form {
    padding: var(--space-2) var(--space-2-5);
  }

  .sb-composer__input {
    font-size: var(--text-body);
  }
}

@media (min-width: 768px) and (pointer: fine) {
  .sb-composer__hint {
    display: block;
  }
}

@media (pointer: coarse) {
  .sb-composer__chip {
    min-height: var(--space-11);
  }
}
</style>
