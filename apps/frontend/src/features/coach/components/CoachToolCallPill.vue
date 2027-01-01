<script setup lang="ts">
import { computed } from 'vue';
import { AlertCircle, CheckCircle2, Wrench } from 'lucide-vue-next';
import type { CoachToolCall } from '../types';

interface Props {
  toolCall: CoachToolCall;
}

const props = defineProps<Props>();

const TOOL_LABELS: Readonly<Record<string, string>> = {
  get_readiness_summary: 'Readiness summary',
  get_readiness_overview: 'Readiness overview',
  lookup_form_cues: 'Form cue lookup',
  get_active_plans: 'Active training plans',
  propose_session_swap: 'Session adaptation diff',
};

const formattedName = computed(() => {
  const mapped = TOOL_LABELS[props.toolCall.name];
  if (mapped) {
    return mapped;
  }
  return props.toolCall.name.replace(/_/g, ' ');
});

const statusLabel = computed(() => {
  if (props.toolCall.status === 'started') return 'Running';
  if (props.toolCall.status === 'failed') return 'Failed';
  return 'Checked';
});
</script>

<template>
  <div
    :class="['sb-tool-pill', `sb-tool-pill--${toolCall.status}`]"
    :aria-label="`${formattedName}: ${statusLabel}${toolCall.summary ? ` — ${toolCall.summary}` : ''}`"
  >
    <span class="sb-tool-pill__icon" aria-hidden="true">
      <span v-if="toolCall.status === 'started'" class="spinner sb-tool-pill__spinner" />
      <AlertCircle v-else-if="toolCall.status === 'failed'" :size="13" />
      <CheckCircle2 v-else :size="13" />
    </span>
    <span class="sb-tool-pill__body">
      <span class="sb-tool-pill__name">
        <Wrench :size="11" class="sb-tool-pill__wrench" aria-hidden="true" />
        {{ formattedName }}
      </span>
      <span v-if="toolCall.summary" class="sb-tool-pill__summary">· {{ toolCall.summary }}</span>
    </span>
  </div>
</template>

<style scoped>
.sb-tool-pill {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  max-width: 100%;
  padding: var(--space-1) var(--space-2-5);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-subtle);
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-caption);
  line-height: 1.35;
}

.sb-tool-pill--completed .sb-tool-pill__icon {
  color: var(--signal-ready);
}

.sb-tool-pill--started .sb-tool-pill__icon {
  color: var(--brand-primary);
}

.sb-tool-pill--failed {
  background-color: var(--signal-rest-soft);
  border-color: var(--signal-rest);
  color: var(--signal-rest-text);
}

.sb-tool-pill__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.sb-tool-pill__spinner {
  width: 12px;
  height: 12px;
}

.sb-tool-pill__body {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1);
  min-width: 0;
}

.sb-tool-pill__name {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-tool-pill--failed .sb-tool-pill__name {
  color: var(--signal-rest-text);
}

.sb-tool-pill__wrench {
  color: var(--text-muted);
}

.sb-tool-pill__summary {
  color: var(--text-secondary);
  overflow-wrap: anywhere;
}
</style>
