import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { ApiProblemError } from '@/lib/apiClient';
import { generateCorrelationId } from '@/lib/trace';
import { COACH_API_KEY } from '../api';
import type {
  AcceptCoachProposalResponse,
  CoachMessage,
  CoachToolCall,
  ConversationDetailResponse,
  ConversationSummary,
  CreateConversationRequest,
  DismissCoachProposalResponse,
  ProposalResponse,
} from '../types';

/** Context metadata passed from Dashboard or Proposals "Discuss with AI Coach" triggers. */
export interface CoachContextHandoff {
  readonly proposalId?: string | undefined;
  readonly planId?: string | undefined;
  readonly title?: string | undefined;
}

function formatCoachError(err: unknown): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return 'Coach request failed. Please try again.';
}

function isAbortError(err: unknown): boolean {
  return err instanceof DOMException && err.name === 'AbortError';
}

function upsertToolCall(list: CoachToolCall[], incoming: CoachToolCall): CoachToolCall[] {
  const idx = list.findIndex((item) => item.tool_call_id === incoming.tool_call_id);
  if (idx === -1) {
    return [...list, incoming];
  }
  return list.map((item, index) => (index === idx ? incoming : item));
}

function replaceProposalInMessages(
  messages: CoachMessage[],
  updated: ProposalResponse,
): CoachMessage[] {
  return messages.map((msg) => {
    const hasMatch = msg.proposal_cards.some((p) => p.proposal_id === updated.proposal_id);
    if (!hasMatch) {
      return msg;
    }
    return {
      ...msg,
      proposal_cards: msg.proposal_cards.map((p) =>
        p.proposal_id === updated.proposal_id ? updated : p,
      ),
    };
  });
}

/** Pinia Setup Store managing Coach conversations, SSE streaming buffer, abort control, and inline proposals. */
export const useCoachStore = defineStore('coach', () => {
  const api = inject(COACH_API_KEY);
  if (!api) {
    throw new Error(
      '[CoachStore] COACH_API_KEY not provided — call app.provide(COACH_API_KEY, ...) before accessing store.',
    );
  }
  const coachApi = api;

  const conversations = ref<ConversationSummary[]>([]);
  const activeConversationId = ref<string | null>(null);
  const activeConversation = ref<ConversationDetailResponse | null>(null);
  const nextCursor = ref<string | null>(null);
  const hasMore = ref(false);
  const loadingList = ref(false);
  const loadingThread = ref(false);
  const streaming = ref(false);
  const streamingMessageId = ref<string | null>(null);
  const listError = ref<string | null>(null);
  const streamError = ref<string | null>(null);
  const lastFailedPrompt = ref<string | null>(null);
  const draftPrompt = ref('');
  const pendingContext = ref<CoachContextHandoff | null>(null);
  const proposalActionLoading = ref<Record<string, boolean>>({});

  let activeAbortController: AbortController | null = null;

  const messages = computed<readonly CoachMessage[]>(
    () => activeConversation.value?.messages ?? [],
  );

  const activeTitle = computed(
    () => activeConversation.value?.title ?? pendingContext.value?.title ?? 'New Coaching Thread',
  );

  function setDraftPrompt(value: string): void {
    draftPrompt.value = value;
  }

  function openWithContext(prompt: string, context?: CoachContextHandoff): void {
    stopGenerating();
    activeConversationId.value = null;
    activeConversation.value = null;
    streamError.value = null;
    lastFailedPrompt.value = null;
    pendingContext.value = context ?? null;
    draftPrompt.value = prompt;
  }

  function startNewConversation(): void {
    stopGenerating();
    activeConversationId.value = null;
    activeConversation.value = null;
    streamError.value = null;
    lastFailedPrompt.value = null;
    pendingContext.value = null;
  }

  function upsertConversationSummary(summary: ConversationSummary): void {
    const existingIdx = conversations.value.findIndex(
      (item) => item.conversation_id === summary.conversation_id,
    );
    if (existingIdx === -1) {
      conversations.value = [summary, ...conversations.value];
    } else {
      const updated = conversations.value.map((item) =>
        item.conversation_id === summary.conversation_id ? summary : item,
      );
      updated.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
      conversations.value = updated;
    }
  }

  async function loadConversations(reset = true): Promise<void> {
    loadingList.value = true;
    listError.value = null;
    try {
      const cursor = reset ? undefined : nextCursor.value;
      const result = await coachApi.listConversations(
        cursor ? { limit: 20, cursor } : { limit: 20 },
      );
      if (reset) {
        conversations.value = result.items;
      } else {
        conversations.value = [...conversations.value, ...result.items];
      }
      nextCursor.value = result.next_cursor;
      hasMore.value = result.has_more;
    } catch (err: unknown) {
      listError.value = formatCoachError(err);
    } finally {
      loadingList.value = false;
    }
  }

  async function loadMoreConversations(): Promise<void> {
    if (!hasMore.value || loadingList.value) {
      return;
    }
    await loadConversations(false);
  }

  async function selectConversation(conversationId: string): Promise<void> {
    if (streaming.value) {
      stopGenerating();
    }
    activeConversationId.value = conversationId;
    loadingThread.value = true;
    streamError.value = null;
    lastFailedPrompt.value = null;
    pendingContext.value = null;
    try {
      const detail = await coachApi.getConversation(conversationId);
      if (activeConversationId.value === conversationId) {
        activeConversation.value = detail;
      }
    } catch (err: unknown) {
      streamError.value = formatCoachError(err);
    } finally {
      loadingThread.value = false;
    }
  }

  async function createConversation(
    payload: CreateConversationRequest = {},
  ): Promise<ConversationDetailResponse> {
    const detail = await coachApi.createConversation(payload);
    activeConversationId.value = detail.conversation_id;
    activeConversation.value = detail;
    upsertConversationSummary({
      conversation_id: detail.conversation_id,
      title: detail.title,
      proposal_id: detail.proposal_id,
      plan_id: detail.plan_id,
      message_count: detail.messages.length,
      last_message_preview: null,
      created_at: detail.created_at,
      updated_at: detail.updated_at,
    });
    return detail;
  }

  async function renameConversation(conversationId: string, title: string): Promise<void> {
    const updated = await coachApi.updateConversation(conversationId, { title });
    upsertConversationSummary(updated);
    if (activeConversation.value?.conversation_id === conversationId) {
      activeConversation.value = {
        ...activeConversation.value,
        title: updated.title,
        updated_at: updated.updated_at,
      };
    }
  }

  async function deleteConversation(conversationId: string): Promise<void> {
    if (activeConversationId.value === conversationId && streaming.value) {
      stopGenerating();
    }
    await coachApi.deleteConversation(conversationId);
    conversations.value = conversations.value.filter(
      (item) => item.conversation_id !== conversationId,
    );
    if (activeConversationId.value === conversationId) {
      activeConversationId.value = null;
      activeConversation.value = null;
    }
  }

  function stopGenerating(): void {
    if (activeAbortController) {
      activeAbortController.abort();
      activeAbortController = null;
    }
  }

  async function sendMessage(rawContent: string): Promise<void> {
    const content = rawContent.trim();
    if (!content || streaming.value) {
      return;
    }

    streamError.value = null;
    lastFailedPrompt.value = null;

    let conversation = activeConversation.value;
    if (!conversation) {
      const ctx = pendingContext.value;
      const createPayload: CreateConversationRequest = {
        ...(ctx?.title ? { title: ctx.title } : { title: content.slice(0, 48) }),
        ...(ctx?.proposalId ? { proposal_id: ctx.proposalId } : {}),
        ...(ctx?.planId ? { plan_id: ctx.planId } : {}),
      };
      try {
        conversation = await createConversation(createPayload);
        pendingContext.value = null;
      } catch (err: unknown) {
        streamError.value = formatCoachError(err);
        lastFailedPrompt.value = content;
        return;
      }
    }

    const convId = conversation.conversation_id;
    const clientMessageId = generateCorrelationId();
    const now = new Date().toISOString();
    let userMsgId = `pending-user-${clientMessageId}`;
    let assistantMsgId = `pending-assistant-${clientMessageId}`;

    const userMsg: CoachMessage = {
      message_id: userMsgId,
      role: 'user',
      content,
      tool_calls: [],
      proposal_cards: [],
      form_cues: [],
      usage: null,
      created_at: now,
    };

    const assistantMsg: CoachMessage = {
      message_id: assistantMsgId,
      role: 'assistant',
      content: '',
      tool_calls: [],
      proposal_cards: [],
      form_cues: [],
      usage: null,
      created_at: now,
    };

    activeConversation.value = {
      ...conversation,
      messages: [...conversation.messages, userMsg, assistantMsg],
      updated_at: now,
    };

    draftPrompt.value = '';
    streaming.value = true;
    streamingMessageId.value = assistantMsgId;
    const controller = new AbortController();
    activeAbortController = controller;

    function getActiveConversation(): ConversationDetailResponse | null {
      return activeConversation.value;
    }

    function updateAssistantMessage(updater: (current: CoachMessage) => CoachMessage): void {
      const current = getActiveConversation();
      if (!current) {
        return;
      }
      activeConversation.value = {
        ...current,
        messages: current.messages.map((msg) =>
          msg.message_id === assistantMsgId ? updater(msg) : msg,
        ),
      };
    }

    try {
      for await (const event of coachApi.streamMessage(
        convId,
        { content, client_message_id: clientMessageId },
        { signal: controller.signal },
      )) {
        switch (event.type) {
          case 'meta': {
            const nextUserId = event.data.user_message_id;
            const nextAssistantId = event.data.assistant_message_id;
            const current = getActiveConversation();
            if (current) {
              activeConversation.value = {
                ...current,
                messages: current.messages.map((msg) => {
                  if (msg.message_id === userMsgId) {
                    return { ...msg, message_id: nextUserId };
                  }
                  if (msg.message_id === assistantMsgId) {
                    return { ...msg, message_id: nextAssistantId };
                  }
                  return msg;
                }),
              };
            }
            userMsgId = nextUserId;
            assistantMsgId = nextAssistantId;
            streamingMessageId.value = nextAssistantId;
            break;
          }
          case 'tool_call': {
            updateAssistantMessage((current) => ({
              ...current,
              tool_calls: upsertToolCall(current.tool_calls, event.data),
            }));
            break;
          }
          case 'delta': {
            updateAssistantMessage((current) => ({
              ...current,
              content: current.content + event.data.text,
            }));
            break;
          }
          case 'proposal_card': {
            updateAssistantMessage((current) => {
              const exists = current.proposal_cards.some(
                (p) => p.proposal_id === event.data.proposal.proposal_id,
              );
              return {
                ...current,
                proposal_cards: exists
                  ? current.proposal_cards.map((p) =>
                      p.proposal_id === event.data.proposal.proposal_id ? event.data.proposal : p,
                    )
                  : [...current.proposal_cards, event.data.proposal],
              };
            });
            break;
          }
          case 'form_cue': {
            updateAssistantMessage((current) => ({
              ...current,
              form_cues: [
                ...current.form_cues,
                {
                  exercise: event.data.exercise,
                  cues: [...event.data.cues],
                  youtube_search_url: event.data.youtube_search_url,
                },
              ],
            }));
            break;
          }
          case 'done': {
            const doneTime = new Date().toISOString();
            updateAssistantMessage((current) => ({
              ...current,
              usage: event.data.usage,
            }));
            const current = getActiveConversation();
            if (current) {
              const finalAssistant = current.messages.find((m) => m.message_id === assistantMsgId);
              upsertConversationSummary({
                conversation_id: convId,
                title: current.title,
                proposal_id: current.proposal_id,
                plan_id: current.plan_id,
                message_count: current.messages.length,
                last_message_preview: finalAssistant
                  ? finalAssistant.content.slice(0, 88)
                  : content.slice(0, 88),
                created_at: current.created_at,
                updated_at: doneTime,
              });
            }
            break;
          }
          case 'error': {
            streamError.value = event.data.message;
            if (event.data.retryable) {
              lastFailedPrompt.value = content;
            }
            break;
          }
        }
      }
    } catch (err: unknown) {
      if (isAbortError(err)) {
        // User intentionally stopped generation; keep partial streamed tokens intact.
        return;
      }
      streamError.value = formatCoachError(err);
      lastFailedPrompt.value = content;
      // Remove empty placeholder assistant bubble on pre-stream failure
      const current = getActiveConversation();
      if (current) {
        const placeholder = current.messages.find((m) => m.message_id === assistantMsgId);
        if (
          placeholder &&
          placeholder.content === '' &&
          placeholder.tool_calls.length === 0 &&
          placeholder.proposal_cards.length === 0 &&
          placeholder.form_cues.length === 0
        ) {
          activeConversation.value = {
            ...current,
            messages: current.messages.filter((m) => m.message_id !== assistantMsgId),
          };
        }
      }
    } finally {
      streaming.value = false;
      streamingMessageId.value = null;
      if (activeAbortController === controller) {
        activeAbortController = null;
      }
    }
  }

  async function retryLastMessage(): Promise<void> {
    const prompt = lastFailedPrompt.value;
    if (!prompt || streaming.value) {
      return;
    }
    lastFailedPrompt.value = null;
    streamError.value = null;
    await sendMessage(prompt);
  }

  async function acceptProposal(
    proposalId: string,
    note?: string,
  ): Promise<AcceptCoachProposalResponse> {
    const convId = activeConversationId.value;
    if (!convId) {
      throw new Error('No active conversation selected for proposal action.');
    }
    proposalActionLoading.value = { ...proposalActionLoading.value, [proposalId]: true };
    try {
      const response = await coachApi.acceptProposal(
        convId,
        proposalId,
        note !== undefined ? { note } : undefined,
      );
      if (activeConversation.value?.conversation_id === convId) {
        activeConversation.value = {
          ...activeConversation.value,
          messages: replaceProposalInMessages(activeConversation.value.messages, response.proposal),
          updated_at: response.proposal.updated_at,
        };
      }
      return response;
    } finally {
      proposalActionLoading.value = { ...proposalActionLoading.value, [proposalId]: false };
    }
  }

  async function dismissProposal(
    proposalId: string,
    reason?: string,
  ): Promise<DismissCoachProposalResponse> {
    const convId = activeConversationId.value;
    if (!convId) {
      throw new Error('No active conversation selected for proposal action.');
    }
    proposalActionLoading.value = { ...proposalActionLoading.value, [proposalId]: true };
    try {
      const response = await coachApi.dismissProposal(
        convId,
        proposalId,
        reason !== undefined ? { reason } : undefined,
      );
      if (activeConversation.value?.conversation_id === convId) {
        activeConversation.value = {
          ...activeConversation.value,
          messages: replaceProposalInMessages(activeConversation.value.messages, response.proposal),
          updated_at: response.proposal.updated_at,
        };
      }
      return response;
    } finally {
      proposalActionLoading.value = { ...proposalActionLoading.value, [proposalId]: false };
    }
  }

  return {
    conversations,
    activeConversationId,
    activeConversation,
    messages,
    activeTitle,
    nextCursor,
    hasMore,
    loadingList,
    loadingThread,
    streaming,
    streamingMessageId,
    listError,
    streamError,
    lastFailedPrompt,
    draftPrompt,
    pendingContext,
    proposalActionLoading,
    setDraftPrompt,
    openWithContext,
    startNewConversation,
    loadConversations,
    loadMoreConversations,
    selectConversation,
    createConversation,
    renameConversation,
    deleteConversation,
    stopGenerating,
    sendMessage,
    retryLastMessage,
    acceptProposal,
    dismissProposal,
  };
});
