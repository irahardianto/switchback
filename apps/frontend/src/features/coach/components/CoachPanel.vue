<script setup lang="ts">
import { computed, inject, nextTick, onMounted, useTemplateRef, watch } from 'vue';
import { storeToRefs } from 'pinia';
import { AlertCircle, Maximize2, MessageSquarePlus, RefreshCw } from 'lucide-vue-next';
import { RouterLink } from 'vue-router';
import { BaseButton, SkeletonLoader } from '@/components/ui';
import { SwitchbackLogo } from '@/components/layout';
import { useToast } from '@/composables/useToast';
import { DASHBOARD_API_KEY, useDashboardStore } from '@/features/dashboard';
import { useCoachStore } from '../store/coach.store';
import CoachComposer from './CoachComposer.vue';
import CoachHistoryChip from './CoachHistoryChip.vue';
import { buildCoachQuickPrompts } from './coachHistoryHelpers';
import CoachMessageBubble from './CoachMessageBubble.vue';

interface Props {
  compact?: boolean | undefined;
  autofocus?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  compact: false,
  autofocus: false,
});

const emit = defineEmits<{
  close: [];
}>();

const store = useCoachStore();
const toast = useToast();
const hasDashboardApi = inject(DASHBOARD_API_KEY, null) !== null;
const dashboardStore = hasDashboardApi ? useDashboardStore() : null;

const {
  conversations,
  activeConversationId,
  activeTitle,
  messages,
  loadingList,
  loadingThread,
  streaming,
  streamingMessageId,
  streamError,
  lastFailedPrompt,
  draftPrompt,
  pendingContext,
  proposalActionLoading,
} = storeToRefs(store);

const scrollEl = useTemplateRef<HTMLElement>('threadScroll');
const composerRef = useTemplateRef<InstanceType<typeof CoachComposer>>('composer');

const composerDraft = computed({
  get: () => draftPrompt.value,
  set: (value: string) => {
    store.setDraftPrompt(value);
  },
});

const isEmptyThread = computed(() => !loadingThread.value && messages.value.length === 0);
const historyCoverage = computed(() => dashboardStore?.historyCoverage ?? null);
const backfillState = computed(() => dashboardStore?.backfillState ?? null);
const syncStatus = computed(() => dashboardStore?.syncStatus ?? null);
const quickPrompts = computed(() =>
  buildCoachQuickPrompts(historyCoverage.value?.years_covered.length ?? 0),
);
const showActiveHistoryStrip = computed(
  () => dashboardStore !== null && !loadingThread.value && !isEmptyThread.value,
);

function isNearBottom(): boolean {
  const el = scrollEl.value;
  if (!el) return true;
  return el.scrollHeight - el.scrollTop - el.clientHeight <= 100;
}

async function scrollToBottom(): Promise<void> {
  await nextTick();
  const el = scrollEl.value;
  if (el && typeof el.scrollTo === 'function') {
    el.scrollTo({ top: el.scrollHeight });
  } else if (el) {
    el.scrollTop = el.scrollHeight;
  }
}

watch(
  () =>
    [
      messages.value.length,
      messages.value.at(-1)?.content ?? '',
      messages.value.at(-1)?.tool_calls.length ?? 0,
      messages.value.at(-1)?.proposal_cards.length ?? 0,
      messages.value.at(-1)?.form_cues.length ?? 0,
    ] as const,
  async (next, prev) => {
    const nextLen = next[0];
    const prevLen = prev[0];
    // Always scroll when a new message is appended/loaded; during streaming chunks only follow if user is near bottom.
    if (nextLen !== prevLen || isNearBottom()) {
      await scrollToBottom();
    }
  },
);

function ensureHistoryContext(): void {
  if (!dashboardStore) return;
  if (!dashboardStore.syncStatus && !dashboardStore.loadingSync) {
    void dashboardStore.loadSyncStatus();
  }
  if (!dashboardStore.historyCoverage && !dashboardStore.loadingCoverage) {
    void dashboardStore.loadHistoryCoverage();
  }
}

onMounted(async () => {
  ensureHistoryContext();
  if (conversations.value.length === 0 && !loadingList.value) {
    await store.loadConversations();
  }
  if (
    !activeConversationId.value &&
    !draftPrompt.value &&
    !pendingContext.value &&
    conversations.value[0]
  ) {
    await store.selectConversation(conversations.value[0].conversation_id);
  }
  if (props.autofocus) {
    composerRef.value?.focus();
  }
});

async function handleSend(content: string): Promise<void> {
  await store.sendMessage(content);
}

async function handleRetry(): Promise<void> {
  await store.retryLastMessage();
}

async function handleAcceptProposal(proposalId: string): Promise<void> {
  try {
    await store.acceptProposal(proposalId);
    toast.success('Adaptation applied', 'Your training schedule has been updated.');
  } catch (err: unknown) {
    toast.error(
      'Could not apply adaptation',
      err instanceof Error ? err.message : 'Please try again.',
    );
  }
}

async function handleDismissProposal(proposalId: string): Promise<void> {
  try {
    await store.dismissProposal(proposalId);
    toast.info('Proposal dismissed', 'Your original scheduled sessions remain unchanged.');
  } catch (err: unknown) {
    toast.error(
      'Could not dismiss proposal',
      err instanceof Error ? err.message : 'Please try again.',
    );
  }
}

function handleNewChat(): void {
  store.startNewConversation();
  composerRef.value?.focus();
}
</script>

<template>
  <section
    :class="['sb-coach-panel', { 'sb-coach-panel--compact': compact }]"
    aria-label="AI Coach conversation"
  >
    <header v-if="compact" class="sb-coach-panel__compact-head">
      <span class="sb-coach-panel__compact-title">{{ activeTitle }}</span>
      <div class="sb-coach-panel__compact-actions">
        <BaseButton
          variant="ghost"
          size="sm"
          aria-label="Start new conversation"
          title="New Chat"
          @click="handleNewChat"
        >
          <template #leading>
            <MessageSquarePlus :size="15" aria-hidden="true" />
          </template>
          New
        </BaseButton>
        <RouterLink
          to="/coach"
          class="sb-coach-panel__expand-link"
          aria-label="Open full AI Coach view"
          title="Open full AI Coach view"
        >
          <Maximize2 :size="15" aria-hidden="true" />
        </RouterLink>
      </div>
    </header>

    <div v-if="showActiveHistoryStrip" class="sb-coach-panel__history-strip">
      <CoachHistoryChip
        :coverage="historyCoverage"
        :backfill="backfillState"
        :sync-status="syncStatus"
        :compact-drawer="compact"
        @close="emit('close')"
      />
    </div>

    <div ref="threadScroll" class="sb-coach-panel__scroll">
      <div :class="['sb-coach-panel__inner', { 'sb-coach-panel__inner--full': !compact }]">
        <div v-if="loadingThread" class="sb-coach-panel__loading">
          <SkeletonLoader variant="card" label="Loading conversation" />
          <SkeletonLoader variant="text" :lines="3" label="Loading messages" />
        </div>

        <div v-else-if="isEmptyThread" class="sb-coach-panel__welcome">
          <SwitchbackLogo :size="36" />
          <h2 class="sb-coach-panel__welcome-title">Switchback Coach</h2>
          <p class="sb-coach-panel__welcome-desc">
            Ask about today’s readiness score, HRV trends, multi-plan adjustments, or targeted
            mobility and form cues.
          </p>
          <div v-if="dashboardStore" class="sb-coach-panel__welcome-chip">
            <CoachHistoryChip
              :coverage="historyCoverage"
              :backfill="backfillState"
              :sync-status="syncStatus"
              :compact-drawer="compact"
              @close="emit('close')"
            />
          </div>
        </div>

        <div
          v-else
          class="sb-coach-panel__thread"
          role="log"
          aria-live="polite"
          aria-relevant="additions"
        >
          <CoachMessageBubble
            v-for="msg in messages"
            :key="msg.message_id"
            :message="msg"
            :streaming="streaming && msg.message_id === streamingMessageId"
            :proposal-loading-map="proposalActionLoading"
            @accept-proposal="handleAcceptProposal"
            @dismiss-proposal="handleDismissProposal"
          />
        </div>

        <div v-if="streamError" class="sb-coach-panel__error" role="alert">
          <AlertCircle :size="16" class="sb-coach-panel__error-icon" aria-hidden="true" />
          <div class="sb-coach-panel__error-body">
            <p class="sb-coach-panel__error-text">{{ streamError }}</p>
            <BaseButton v-if="lastFailedPrompt" variant="secondary" size="sm" @click="handleRetry">
              <template #leading>
                <RefreshCw :size="13" aria-hidden="true" />
              </template>
              Retry last message
            </BaseButton>
          </div>
        </div>
      </div>
    </div>

    <div
      :class="[
        'sb-coach-panel__composer-wrap',
        { 'sb-coach-panel__composer-wrap--full': !compact },
      ]"
    >
      <CoachComposer
        ref="composer"
        v-model="composerDraft"
        :streaming="streaming"
        :show-quick-prompts="isEmptyThread"
        :quick-prompts="quickPrompts"
        :safe-bottom="compact"
        @send="handleSend"
        @stop="store.stopGenerating()"
      />
    </div>
  </section>
</template>

<style scoped>
.sb-coach-panel {
  display: flex;
  flex-direction: column;
  flex: 1;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  background-color: var(--bg-canvas);
}

.sb-coach-panel--compact {
  background-color: var(--bg-elevated);
}

.sb-coach-panel__compact-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-2-5) var(--space-4);
  border-bottom: 1px solid var(--border-hairline);
  background-color: var(--bg-surface);
  flex-shrink: 0;
}

.sb-coach-panel__compact-title {
  font-family: var(--font-display);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-coach-panel__compact-actions {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  flex-shrink: 0;
}

.sb-coach-panel__expand-link {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: var(--radius-sm);
  color: var(--text-secondary);
  text-decoration: none;
  transition: var(--transition-colors);
}

.sb-coach-panel__expand-link:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-coach-panel__history-strip {
  display: flex;
  justify-content: flex-start;
  padding: var(--space-1-5) var(--space-3-5);
  border-bottom: 1px solid var(--border-hairline);
  background-color: var(--bg-surface);
  flex-shrink: 0;
}

.sb-coach-panel__welcome-chip {
  margin-top: var(--space-1);
}

.sb-coach-panel__scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  padding: var(--space-3-5) var(--space-3-5);
}

.sb-coach-panel__inner {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
  width: 100%;
}

.sb-coach-panel__inner--full {
  max-width: 860px;
  margin: 0 auto;
}

.sb-coach-panel__loading {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-coach-panel__welcome {
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  gap: var(--space-3);
  padding: var(--space-8) var(--space-4);
}

.sb-coach-panel__welcome-title {
  font-family: var(--font-display);
  font-size: var(--text-h2);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-coach-panel__welcome-desc {
  margin: 0;
  max-width: 44ch;
  font-size: var(--text-body-sm);
  line-height: 1.55;
  color: var(--text-secondary);
}

.sb-coach-panel__thread {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-coach-panel__error {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2-5);
  padding: var(--space-3);
  border-radius: var(--radius-md);
  border: 1px solid var(--signal-rest);
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
}

.sb-coach-panel__error-icon {
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-coach-panel__error-body {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--space-2);
}

.sb-coach-panel__error-text {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.45;
}

.sb-coach-panel__composer-wrap {
  width: 100%;
  flex-shrink: 0;
}

.sb-coach-panel__composer-wrap--full {
  background-color: var(--bg-surface);
  border-top: 1px solid var(--border-hairline);
}

.sb-coach-panel__composer-wrap--full :deep(.sb-composer) {
  max-width: 860px;
  margin: 0 auto;
  border-top: 0;
}

@media (min-width: 768px) {
  .sb-coach-panel__scroll {
    padding: var(--space-5) var(--space-6);
  }

  .sb-coach-panel__inner,
  .sb-coach-panel__thread {
    gap: var(--space-5);
  }
}

@media (pointer: coarse), (max-width: 767px) {
  .sb-coach-panel__expand-link {
    min-width: var(--space-11);
    min-height: var(--space-11);
  }
}
</style>
