import type { Ref } from 'vue';
import { generateCorrelationId } from '@/lib/trace';
import type { CoachApi } from '../api';
import type {
  AcceptCoachProposalResponse,
  CoachSseEvent,
  ConversationDetailResponse,
  ConversationSummary,
  CreateConversationRequest,
  DismissCoachProposalResponse,
  ProposalResponse,
} from '../types';
import {
  buildSummaryAfterDone,
  formatCoachError,
  isAbortError,
  isPlaceholderEmpty,
  makePendingMessagePair,
  reduceAssistantEvent,
  renameMessageIds,
  replaceProposalInMessages,
  updateAssistantMessageById,
  upsertSummarySorted,
} from './coachStreamState';

/** Context metadata passed from Dashboard or Proposals "Discuss with AI Coach" triggers. */
export interface CoachContextHandoff {
  readonly proposalId?: string | undefined;
  readonly planId?: string | undefined;
  readonly title?: string | undefined;
}

export interface CoachStoreState {
  readonly conversations: Ref<ConversationSummary[]>;
  readonly activeConversationId: Ref<string | null>;
  readonly activeConversation: Ref<ConversationDetailResponse | null>;
  readonly nextCursor: Ref<string | null>;
  readonly hasMore: Ref<boolean>;
  readonly loadingList: Ref<boolean>;
  readonly loadingThread: Ref<boolean>;
  readonly streaming: Ref<boolean>;
  readonly streamingMessageId: Ref<string | null>;
  readonly listError: Ref<string | null>;
  readonly streamError: Ref<string | null>;
  readonly lastFailedPrompt: Ref<string | null>;
  readonly draftPrompt: Ref<string>;
  readonly pendingContext: Ref<CoachContextHandoff | null>;
  readonly proposalActionLoading: Ref<Record<string, boolean>>;
}

interface StreamCursor {
  readonly convId: string;
  readonly content: string;
  userMsgId: string;
  assistantMsgId: string;
}

function applyStreamEvent(
  state: CoachStoreState,
  cursor: StreamCursor,
  event: CoachSseEvent,
): void {
  if (event.type === 'meta') {
    const nextUserId = event.data.user_message_id;
    const nextAssistantId = event.data.assistant_message_id;
    if (state.activeConversation.value) {
      state.activeConversation.value = renameMessageIds(state.activeConversation.value, {
        prevUserId: cursor.userMsgId,
        prevAssistantId: cursor.assistantMsgId,
        nextUserId,
        nextAssistantId,
      });
    }
    cursor.userMsgId = nextUserId;
    cursor.assistantMsgId = nextAssistantId;
    state.streamingMessageId.value = nextAssistantId;
    return;
  }
  if (event.type === 'error') {
    state.streamError.value = event.data.message;
    if (event.data.retryable) {
      state.lastFailedPrompt.value = cursor.content;
    }
    return;
  }
  if (state.activeConversation.value) {
    state.activeConversation.value = updateAssistantMessageById(
      state.activeConversation.value,
      cursor.assistantMsgId,
      (current) => reduceAssistantEvent(current, event),
    );
  }
  if (event.type === 'done' && state.activeConversation.value) {
    const summary = buildSummaryAfterDone(
      state.activeConversation.value,
      cursor.convId,
      cursor.assistantMsgId,
      cursor.content,
    );
    state.conversations.value = upsertSummarySorted(state.conversations.value, summary);
  }
}

function removeEmptyPlaceholder(state: CoachStoreState, assistantMsgId: string): void {
  const current = state.activeConversation.value;
  if (!current) return;
  const placeholder = current.messages.find((m) => m.message_id === assistantMsgId);
  if (isPlaceholderEmpty(placeholder)) {
    state.activeConversation.value = {
      ...current,
      messages: current.messages.filter((m) => m.message_id !== assistantMsgId),
    };
  }
}

async function runProposalDecision<TResult extends { proposal: ProposalResponse }>(
  state: CoachStoreState,
  proposalId: string,
  execute: (convId: string) => Promise<TResult>,
): Promise<TResult> {
  const convId = state.activeConversationId.value;
  if (!convId) {
    throw new Error('No active conversation selected for proposal action.');
  }
  state.proposalActionLoading.value = { ...state.proposalActionLoading.value, [proposalId]: true };
  try {
    const response = await execute(convId);
    if (state.activeConversation.value?.conversation_id === convId) {
      state.activeConversation.value = {
        ...state.activeConversation.value,
        messages: replaceProposalInMessages(
          state.activeConversation.value.messages,
          response.proposal,
        ),
        updated_at: response.proposal.updated_at,
      };
    }
    return response;
  } finally {
    state.proposalActionLoading.value = {
      ...state.proposalActionLoading.value,
      [proposalId]: false,
    };
  }
}

/** Coordinates Coach conversation lifecycle, SSE streaming, and proposal actions. */
export class CoachActionsController {
  private activeAbortController: AbortController | null = null;

  constructor(
    private readonly coachApi: CoachApi,
    private readonly state: CoachStoreState,
  ) {}

  setDraftPrompt(value: string): void {
    this.state.draftPrompt.value = value;
  }

  stopGenerating(): void {
    this.activeAbortController?.abort();
    this.activeAbortController = null;
  }

  private resetActiveThread(context: CoachContextHandoff | null, prompt?: string): void {
    this.stopGenerating();
    this.state.activeConversationId.value = null;
    this.state.activeConversation.value = null;
    this.state.streamError.value = null;
    this.state.lastFailedPrompt.value = null;
    this.state.pendingContext.value = context;
    if (prompt !== undefined) this.state.draftPrompt.value = prompt;
  }

  openWithContext(prompt: string, context?: CoachContextHandoff): void {
    this.resetActiveThread(context ?? null, prompt);
  }

  startNewConversation(): void {
    this.resetActiveThread(null);
  }

  async loadConversations(reset = true): Promise<void> {
    this.state.loadingList.value = true;
    this.state.listError.value = null;
    try {
      const cursor = reset ? undefined : this.state.nextCursor.value;
      const result = await this.coachApi.listConversations(
        cursor ? { limit: 20, cursor } : { limit: 20 },
      );
      this.state.conversations.value = reset
        ? result.items
        : [...this.state.conversations.value, ...result.items];
      this.state.nextCursor.value = result.next_cursor;
      this.state.hasMore.value = result.has_more;
    } catch (err: unknown) {
      this.state.listError.value = formatCoachError(err);
    } finally {
      this.state.loadingList.value = false;
    }
  }

  async loadMoreConversations(): Promise<void> {
    if (this.state.hasMore.value && !this.state.loadingList.value) {
      await this.loadConversations(false);
    }
  }

  async selectConversation(conversationId: string): Promise<void> {
    if (this.state.streaming.value) this.stopGenerating();
    this.state.activeConversationId.value = conversationId;
    this.state.loadingThread.value = true;
    this.state.streamError.value = null;
    this.state.lastFailedPrompt.value = null;
    this.state.pendingContext.value = null;
    try {
      const detail = await this.coachApi.getConversation(conversationId);
      if (this.state.activeConversationId.value === conversationId) {
        this.state.activeConversation.value = detail;
      }
    } catch (err: unknown) {
      this.state.streamError.value = formatCoachError(err);
    } finally {
      this.state.loadingThread.value = false;
    }
  }

  async createConversation(
    payload: CreateConversationRequest = {},
  ): Promise<ConversationDetailResponse> {
    const detail = await this.coachApi.createConversation(payload);
    this.state.activeConversationId.value = detail.conversation_id;
    this.state.activeConversation.value = detail;
    this.state.conversations.value = upsertSummarySorted(this.state.conversations.value, {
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

  async renameConversation(conversationId: string, title: string): Promise<void> {
    const updated = await this.coachApi.updateConversation(conversationId, { title });
    this.state.conversations.value = upsertSummarySorted(this.state.conversations.value, updated);
    if (this.state.activeConversation.value?.conversation_id === conversationId) {
      this.state.activeConversation.value = {
        ...this.state.activeConversation.value,
        title: updated.title,
        updated_at: updated.updated_at,
      };
    }
  }

  async deleteConversation(conversationId: string): Promise<void> {
    if (this.state.activeConversationId.value === conversationId && this.state.streaming.value) {
      this.stopGenerating();
    }
    await this.coachApi.deleteConversation(conversationId);
    this.state.conversations.value = this.state.conversations.value.filter(
      (item) => item.conversation_id !== conversationId,
    );
    if (this.state.activeConversationId.value === conversationId) {
      this.state.activeConversationId.value = null;
      this.state.activeConversation.value = null;
    }
  }

  private async ensureConversation(content: string): Promise<ConversationDetailResponse | null> {
    if (this.state.activeConversation.value) return this.state.activeConversation.value;
    const ctx = this.state.pendingContext.value;
    const payload: CreateConversationRequest = {
      title: ctx?.title ?? content.slice(0, 48),
      ...(ctx?.proposalId ? { proposal_id: ctx.proposalId } : {}),
      ...(ctx?.planId ? { plan_id: ctx.planId } : {}),
    };
    try {
      const created = await this.createConversation(payload);
      this.state.pendingContext.value = null;
      return created;
    } catch (err: unknown) {
      this.state.streamError.value = formatCoachError(err);
      this.state.lastFailedPrompt.value = content;
      return null;
    }
  }

  async sendMessage(rawContent: string): Promise<void> {
    const content = rawContent.trim();
    if (!content || this.state.streaming.value) return;
    this.state.streamError.value = null;
    this.state.lastFailedPrompt.value = null;

    const conversation = await this.ensureConversation(content);
    if (!conversation) return;

    const clientMessageId = generateCorrelationId();
    const cursor: StreamCursor = {
      convId: conversation.conversation_id,
      content,
      userMsgId: `pending-user-${clientMessageId}`,
      assistantMsgId: `pending-assistant-${clientMessageId}`,
    };
    const now = new Date().toISOString();
    const pair = makePendingMessagePair(cursor.userMsgId, cursor.assistantMsgId, content, now);
    this.state.activeConversation.value = {
      ...conversation,
      messages: [...conversation.messages, ...pair],
      updated_at: now,
    };
    this.state.draftPrompt.value = '';
    this.state.streaming.value = true;
    this.state.streamingMessageId.value = cursor.assistantMsgId;
    const controller = new AbortController();
    this.activeAbortController = controller;

    try {
      for await (const event of this.coachApi.streamMessage(
        cursor.convId,
        { content, client_message_id: clientMessageId },
        { signal: controller.signal },
      )) {
        applyStreamEvent(this.state, cursor, event);
      }
    } catch (err: unknown) {
      if (isAbortError(err)) return;
      this.state.streamError.value = formatCoachError(err);
      this.state.lastFailedPrompt.value = content;
      removeEmptyPlaceholder(this.state, cursor.assistantMsgId);
    } finally {
      this.state.streaming.value = false;
      this.state.streamingMessageId.value = null;
      if (this.activeAbortController === controller) this.activeAbortController = null;
    }
  }

  async retryLastMessage(): Promise<void> {
    const prompt = this.state.lastFailedPrompt.value;
    if (!prompt || this.state.streaming.value) return;
    this.state.lastFailedPrompt.value = null;
    this.state.streamError.value = null;
    await this.sendMessage(prompt);
  }

  acceptProposal(proposalId: string, note?: string): Promise<AcceptCoachProposalResponse> {
    return runProposalDecision(this.state, proposalId, (convId) =>
      this.coachApi.acceptProposal(convId, proposalId, note !== undefined ? { note } : undefined),
    );
  }

  dismissProposal(proposalId: string, reason?: string): Promise<DismissCoachProposalResponse> {
    return runProposalDecision(this.state, proposalId, (convId) =>
      this.coachApi.dismissProposal(
        convId,
        proposalId,
        reason !== undefined ? { reason } : undefined,
      ),
    );
  }
}
