import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { COACH_API_KEY } from '../api';
import type { CoachMessage, ConversationDetailResponse, ConversationSummary } from '../types';
import { CoachActionsController } from './coachActions';
import type { CoachContextHandoff, CoachStoreState } from './coachActions';

export type { CoachContextHandoff };

function createCoachState(): CoachStoreState {
  return {
    conversations: ref<ConversationSummary[]>([]),
    activeConversationId: ref<string | null>(null),
    activeConversation: ref<ConversationDetailResponse | null>(null),
    nextCursor: ref<string | null>(null),
    hasMore: ref(false),
    loadingList: ref(false),
    loadingThread: ref(false),
    streaming: ref(false),
    streamingMessageId: ref<string | null>(null),
    listError: ref<string | null>(null),
    streamError: ref<string | null>(null),
    lastFailedPrompt: ref<string | null>(null),
    draftPrompt: ref(''),
    pendingContext: ref<CoachContextHandoff | null>(null),
    proposalActionLoading: ref<Record<string, boolean>>({}),
  };
}

/** Pinia Setup Store managing Coach conversations, SSE streaming buffer, abort control, and inline proposals. */
export const useCoachStore = defineStore('coach', () => {
  const api = inject(COACH_API_KEY);
  if (!api) {
    throw new Error(
      '[CoachStore] COACH_API_KEY not provided — call app.provide(COACH_API_KEY, ...) before accessing store.',
    );
  }

  const state = createCoachState();
  const actions = new CoachActionsController(api, state);
  const messages = computed<readonly CoachMessage[]>(
    () => state.activeConversation.value?.messages ?? [],
  );
  const activeTitle = computed(
    () =>
      state.activeConversation.value?.title ??
      state.pendingContext.value?.title ??
      'New Coaching Thread',
  );

  return {
    ...state,
    messages,
    activeTitle,
    setDraftPrompt: (value: string) => {
      actions.setDraftPrompt(value);
    },
    openWithContext: (prompt: string, context?: CoachContextHandoff) => {
      actions.openWithContext(prompt, context);
    },
    startNewConversation: () => {
      actions.startNewConversation();
    },
    loadConversations: (reset?: boolean) => actions.loadConversations(reset),
    loadMoreConversations: () => actions.loadMoreConversations(),
    selectConversation: (conversationId: string) => actions.selectConversation(conversationId),
    createConversation: (payload?: Parameters<CoachActionsController['createConversation']>[0]) =>
      actions.createConversation(payload),
    renameConversation: (conversationId: string, title: string) =>
      actions.renameConversation(conversationId, title),
    deleteConversation: (conversationId: string) => actions.deleteConversation(conversationId),
    stopGenerating: () => {
      actions.stopGenerating();
    },
    sendMessage: (rawContent: string) => actions.sendMessage(rawContent),
    retryLastMessage: () => actions.retryLastMessage(),
    acceptProposal: (proposalId: string, note?: string) => actions.acceptProposal(proposalId, note),
    dismissProposal: (proposalId: string, reason?: string) =>
      actions.dismissProposal(proposalId, reason),
  };
});
