<script setup lang="ts">
import { computed } from 'vue';
import { SwitchbackLogo } from '@/components/layout';
import { formatTimestampShort } from '@/lib/format';
import { parseMarkdownSubset } from '../markdownSubset';
import type { CoachMessage } from '../types';
import CoachFormCueCard from './CoachFormCueCard.vue';
import CoachInlineProposalCard from './CoachInlineProposalCard.vue';
import CoachToolCallPill from './CoachToolCallPill.vue';

interface Props {
  message: CoachMessage;
  streaming?: boolean | undefined;
  proposalLoadingMap?: Readonly<Record<string, boolean>> | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  streaming: false,
  proposalLoadingMap: () => ({}),
});

const emit = defineEmits<{
  acceptProposal: [proposalId: string];
  dismissProposal: [proposalId: string];
}>();

const isUser = computed(() => props.message.role === 'user');
const blocks = computed(() => parseMarkdownSubset(props.message.content));
const formattedTime = computed(() => formatTimestampShort(props.message.created_at));
const streamingStatusLabel = computed(() => {
  if (!props.streaming || props.message.content.length > 0) {
    return null;
  }
  const hasActiveTool = props.message.tool_calls.some((tc) => tc.status === 'started');
  if (hasActiveTool) {
    return 'Reading your latest metrics…';
  }
  if (props.message.tool_calls.length > 0) {
    return 'Synthesizing coaching response…';
  }
  return 'Analyzing your training context…';
});
</script>

<template>
  <article
    :class="['sb-msg', isUser ? 'sb-msg--user' : 'sb-msg--assistant']"
    :aria-label="isUser ? 'Your message' : 'AI Coach reply'"
  >
    <!-- User Bubble -->
    <div v-if="isUser" class="sb-msg__user-bubble">
      <p class="sb-msg__user-text">{{ message.content }}</p>
      <span class="font-telemetry sb-msg__time">{{ formattedTime }}</span>
    </div>

    <!-- Assistant Editorial Turn -->
    <div v-else class="sb-msg__assistant-turn">
      <div class="sb-msg__assistant-head">
        <SwitchbackLogo :size="20" />
        <span class="sb-msg__author">Switchback Coach</span>
        <span v-if="formattedTime !== '—'" class="font-telemetry sb-msg__time">
          {{ formattedTime }}
        </span>
      </div>

      <div
        v-if="message.tool_calls.length > 0"
        class="sb-msg__tools"
        aria-label="Checked data sources"
      >
        <CoachToolCallPill
          v-for="tc in message.tool_calls"
          :key="tc.tool_call_id"
          :tool-call="tc"
        />
      </div>

      <div v-if="streamingStatusLabel" class="sb-msg__status" role="status" aria-live="polite">
        <span class="spinner sb-msg__status-spinner" aria-hidden="true" />
        <span>{{ streamingStatusLabel }}</span>
      </div>

      <div
        v-if="blocks.length > 0 || (streaming && !streamingStatusLabel)"
        class="sb-msg__prose prose-measure"
      >
        <template v-for="(block, bIdx) in blocks" :key="`b-${bIdx}`">
          <h4 v-if="block.kind === 'heading'" class="sb-msg__md-heading">
            <template v-for="(span, sIdx) in block.inlines" :key="`s-${sIdx}`">
              <strong v-if="span.kind === 'strong'">{{ span.text }}</strong>
              <em v-else-if="span.kind === 'em'">{{ span.text }}</em>
              <code v-else-if="span.kind === 'code'" class="sb-msg__code">{{ span.text }}</code>
              <template v-else>{{ span.text }}</template>
            </template>
          </h4>

          <ul v-else-if="block.kind === 'unordered-list'" class="sb-msg__md-list">
            <li v-for="(item, iIdx) in block.items" :key="`ul-${iIdx}`">
              <template v-for="(span, sIdx) in item" :key="`s-${sIdx}`">
                <strong v-if="span.kind === 'strong'">{{ span.text }}</strong>
                <em v-else-if="span.kind === 'em'">{{ span.text }}</em>
                <code v-else-if="span.kind === 'code'" class="sb-msg__code">{{ span.text }}</code>
                <template v-else>{{ span.text }}</template>
              </template>
            </li>
          </ul>

          <ol
            v-else-if="block.kind === 'ordered-list'"
            class="sb-msg__md-list sb-msg__md-list--ordered"
          >
            <li v-for="(item, iIdx) in block.items" :key="`ol-${iIdx}`">
              <template v-for="(span, sIdx) in item" :key="`s-${sIdx}`">
                <strong v-if="span.kind === 'strong'">{{ span.text }}</strong>
                <em v-else-if="span.kind === 'em'">{{ span.text }}</em>
                <code v-else-if="span.kind === 'code'" class="sb-msg__code">{{ span.text }}</code>
                <template v-else>{{ span.text }}</template>
              </template>
            </li>
          </ol>

          <p v-else class="sb-msg__md-para">
            <template v-for="(line, lIdx) in block.lines" :key="`l-${lIdx}`">
              <br v-if="lIdx > 0" />
              <template v-for="(span, sIdx) in line" :key="`s-${sIdx}`">
                <strong v-if="span.kind === 'strong'">{{ span.text }}</strong>
                <em v-else-if="span.kind === 'em'">{{ span.text }}</em>
                <code v-else-if="span.kind === 'code'" class="sb-msg__code">{{ span.text }}</code>
                <template v-else>{{ span.text }}</template>
              </template>
            </template>
          </p>
        </template>

        <span v-if="streaming" class="sb-msg__caret stream-caret" aria-label="Generating reply" />
      </div>

      <div v-if="message.proposal_cards.length > 0" class="sb-msg__cards">
        <CoachInlineProposalCard
          v-for="proposal in message.proposal_cards"
          :key="proposal.proposal_id"
          :proposal="proposal"
          :loading="Boolean(proposalLoadingMap[proposal.proposal_id])"
          @accept="emit('acceptProposal', $event)"
          @dismiss="emit('dismissProposal', $event)"
        />
      </div>

      <div v-if="message.form_cues.length > 0" class="sb-msg__cards">
        <CoachFormCueCard
          v-for="(cue, cIdx) in message.form_cues"
          :key="`${cue.exercise}-${cIdx}`"
          :cue="cue"
        />
      </div>

      <div v-if="message.usage" class="font-telemetry sb-msg__usage">
        <span>{{ message.usage.provider }}</span>
        <span>·</span>
        <span>{{ message.usage.model }}</span>
        <span>·</span>
        <span>{{ message.usage.input_tokens + message.usage.output_tokens }} tok</span>
      </div>
    </div>
  </article>
</template>

<style scoped>
.sb-msg {
  display: flex;
  flex-direction: column;
  width: 100%;
}

.sb-msg--user {
  align-items: flex-end;
}

.sb-msg__user-bubble {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  max-width: min(82%, var(--measure-prose));
  padding: var(--space-3) var(--space-4);
  background-color: var(--brand-soft);
  color: var(--text-primary);
  border-radius: var(--radius-lg) var(--radius-lg) var(--radius-xs) var(--radius-lg);
}

.sb-msg__user-text {
  margin: 0;
  font-size: var(--text-body);
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.sb-msg__assistant-turn {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  width: 100%;
  padding-top: var(--space-2);
}

.sb-msg__assistant-head {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.sb-msg__author {
  font-family: var(--font-display);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-msg__time {
  font-size: 0.6875rem;
  color: var(--text-muted);
}

.sb-msg__tools {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1-5);
}

.sb-msg__status {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-msg__status-spinner {
  width: 14px;
  height: 14px;
  color: var(--brand-primary);
  flex-shrink: 0;
}

.sb-msg__prose {
  display: flex;
  flex-direction: column;
  gap: var(--space-2-5);
  font-size: var(--text-body);
  line-height: 1.58;
  color: var(--text-primary);
  overflow-wrap: anywhere;
}

.sb-msg__md-heading {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
  margin: 0;
}

.sb-msg__md-para {
  margin: 0;
}

.sb-msg__md-list {
  margin: 0;
  padding-left: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.sb-msg__code {
  padding: 1px 5px;
  border-radius: var(--radius-xs);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
  font-family: var(--font-mono);
  font-size: var(--text-code);
  font-variant-numeric: tabular-nums;
}

.sb-msg__caret {
  display: inline-block;
  width: 2px;
  height: 1.05em;
  background-color: var(--brand-primary);
  vertical-align: text-bottom;
  border-radius: 1px;
}

.sb-msg__cards {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-msg__usage {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-1-5);
  font-size: 0.6875rem;
  color: var(--text-muted);
}
</style>
