import { ApiProblemError } from '@/lib/apiClient';
import {
  AcceptCoachProposalRequestSchema,
  CreateConversationRequestSchema,
  DismissCoachProposalRequestSchema,
  SendCoachMessageRequestSchema,
  UpdateConversationRequestSchema,
} from '../types';
import type {
  AcceptCoachProposalRequest,
  AcceptCoachProposalResponse,
  CoachFormCue,
  CoachIntent,
  CoachMessage,
  CoachSseEvent,
  CoachToolCall,
  ConversationDetailResponse,
  ConversationListResponse,
  ConversationSummary,
  CreateConversationRequest,
  DismissCoachProposalRequest,
  DismissCoachProposalResponse,
  ProposalResponse,
  SendCoachMessageRequest,
  UpdateConversationRequest,
} from '../types';
import type { CoachApi, ListConversationsParams, StreamCoachMessageOptions } from './index';
import {
  buildMockReplyText,
  classifyMockIntent,
  createGluteBridgeCue,
  createInitialConversations,
  createInitialProposal,
  toConversationSummary,
  tokenizeReply,
  waitWithAbort,
} from './mockFixtures';

/** Options for configuring deterministic mock Coach streaming timing. */
export interface MockCoachApiOptions {
  readonly chunkDelayMs?: number;
}

function problemError(status: 404 | 409, instance: string, detail: string): ApiProblemError {
  return new ApiProblemError({
    status,
    problemType:
      status === 404 ? 'urn:switchback:problem:not-found' : 'urn:switchback:problem:conflict',
    title: status === 404 ? 'Not Found' : 'Conflict',
    detail,
    instance,
    correlationId: status === 404 ? 'mock-coach-404' : 'mock-coach-409',
  });
}

function resolveTurnFlags(
  prompt: string,
  intent: CoachIntent,
): {
  includeCue: boolean;
  includeProposal: boolean;
} {
  const lower = prompt.toLowerCase();
  const includeCue =
    intent === 'form_guidance' || lower.includes('glute') || lower.includes('drill');
  const includeProposal =
    intent === 'modify_plan' ||
    intent === 'create_plan' ||
    lower.includes('swap') ||
    lower.includes('adjust');
  return { includeCue, includeProposal };
}

interface TurnContext {
  readonly conversationId: string;
  readonly conv: ConversationDetailResponse;
  readonly userMsgId: string;
  readonly assistantMsgId: string;
  readonly seq: number;
  readonly intent: CoachIntent;
  readonly prompt: string;
  readonly signal: AbortSignal | undefined;
}

class MockCoachApi implements CoachApi {
  private readonly chunkDelayMs: number;
  private readonly conversations = new Map<string, ConversationDetailResponse>();
  private readonly proposals = new Map<string, ProposalResponse>();
  private seq = 100;

  constructor(options: MockCoachApiOptions = {}) {
    this.chunkDelayMs = options.chunkDelayMs ?? 10;
    for (const conv of createInitialConversations()) {
      this.conversations.set(conv.conversation_id, structuredClone(conv));
      for (const msg of conv.messages) {
        for (const prop of msg.proposal_cards) {
          this.proposals.set(prop.proposal_id, structuredClone(prop));
        }
      }
    }
  }

  private resolveDecidableProposal(
    conversationId: string,
    proposalId: string,
    action: 'accept' | 'dismiss',
  ): { conv: ConversationDetailResponse; existing: ProposalResponse } | ApiProblemError {
    const path = `/api/v1/coach/conversations/${conversationId}/proposals/${proposalId}/${action}`;
    const conv = this.conversations.get(conversationId);
    if (!conv) return problemError(404, path, `Conversation ${conversationId} not found.`);
    const existing = this.proposals.get(proposalId);
    if (!existing) return problemError(404, path, `Proposal ${proposalId} not found.`);
    if (existing.status !== 'pending' && existing.status !== 'escalated') {
      return problemError(409, path, `Proposal ${proposalId} is already ${existing.status}.`);
    }
    return { conv, existing };
  }

  private commitProposalDecision(
    conv: ConversationDetailResponse,
    existing: ProposalResponse,
    status: 'accepted' | 'dismissed',
    note: string,
  ): ProposalResponse {
    const now = new Date().toISOString();
    const updated: ProposalResponse = {
      ...existing,
      status,
      decision_note: note,
      decided_at: now,
      updated_at: now,
    };
    this.proposals.set(existing.proposal_id, structuredClone(updated));
    for (const msg of conv.messages) {
      msg.proposal_cards = msg.proposal_cards.map((card) =>
        card.proposal_id === existing.proposal_id ? structuredClone(updated) : card,
      );
    }
    return updated;
  }

  private async *emitToolCalls(
    turn: TurnContext,
    includeCue: boolean,
  ): AsyncGenerator<CoachSseEvent, CoachToolCall[]> {
    const toolCalls: CoachToolCall[] = [];
    const readinessCallId = `tc-${turn.seq}-1`;
    yield {
      type: 'tool_call',
      data: {
        tool_call_id: readinessCallId,
        name: 'get_readiness_summary',
        status: 'started',
        summary: null,
      },
    };
    await waitWithAbort(this.chunkDelayMs, turn.signal);

    const readinessDone: CoachToolCall = {
      tool_call_id: readinessCallId,
      name: 'get_readiness_summary',
      status: 'completed',
      summary: 'Readiness 52 (caution) · HRV 47.2 ms · ACWR 1.42',
    };
    toolCalls.push(readinessDone);
    yield { type: 'tool_call', data: readinessDone };

    if (includeCue) {
      const cueDone: CoachToolCall = {
        tool_call_id: `tc-${turn.seq}-2`,
        name: 'lookup_form_cues',
        status: 'completed',
        summary: 'Single-Leg Glute Bridge activation cues',
      };
      toolCalls.push(cueDone);
      yield { type: 'tool_call', data: cueDone };
    }
    return toolCalls;
  }

  private *emitTurnAttachments(
    turn: TurnContext,
    includeProposal: boolean,
    includeCue: boolean,
  ): Generator<CoachSseEvent, { proposalCards: ProposalResponse[]; formCues: CoachFormCue[] }> {
    const proposalCards: ProposalResponse[] = [];
    if (includeProposal) {
      this.seq += 1;
      const now = new Date().toISOString();
      const proposal: ProposalResponse = {
        ...createInitialProposal(),
        proposal_id: `prop-${this.seq}`,
        trigger: 'coach',
        escalated_conversation_id: turn.conversationId,
        created_at: now,
        updated_at: now,
      };
      this.proposals.set(proposal.proposal_id, structuredClone(proposal));
      proposalCards.push(proposal);
      yield { type: 'proposal_card', data: { message_id: turn.assistantMsgId, proposal } };
    }

    const formCues: CoachFormCue[] = [];
    if (includeCue) {
      const cue = createGluteBridgeCue();
      formCues.push(cue);
      yield { type: 'form_cue', data: { message_id: turn.assistantMsgId, ...cue } };
    }
    return { proposalCards, formCues };
  }

  listConversations(params?: ListConversationsParams): Promise<ConversationListResponse> {
    const limit = Math.min(Math.max(params?.limit ?? 20, 1), 100);
    const sorted = Array.from(this.conversations.values())
      .map(toConversationSummary)
      .sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    return Promise.resolve({
      items: sorted.slice(0, limit),
      next_cursor: null,
      has_more: sorted.length > limit,
      total_count: sorted.length,
    });
  }

  createConversation(payload: CreateConversationRequest = {}): Promise<ConversationDetailResponse> {
    const validated = CreateConversationRequestSchema.parse(payload);
    this.seq += 1;
    const now = new Date().toISOString();
    const created: ConversationDetailResponse = {
      conversation_id: `conv-${this.seq}`,
      title: validated.title ?? 'New Coaching Thread',
      proposal_id: validated.proposal_id ?? null,
      plan_id: validated.plan_id ?? null,
      messages: [],
      created_at: now,
      updated_at: now,
    };
    this.conversations.set(created.conversation_id, created);
    return Promise.resolve(structuredClone(created));
  }

  getConversation(conversationId: string): Promise<ConversationDetailResponse> {
    const conv = this.conversations.get(conversationId);
    if (!conv) {
      return Promise.reject(
        problemError(
          404,
          `/api/v1/coach/conversations/${conversationId}`,
          `Conversation ${conversationId} not found.`,
        ),
      );
    }
    return Promise.resolve(structuredClone(conv));
  }

  updateConversation(
    conversationId: string,
    payload: UpdateConversationRequest,
  ): Promise<ConversationSummary> {
    const validated = UpdateConversationRequestSchema.parse(payload);
    const conv = this.conversations.get(conversationId);
    if (!conv) {
      return Promise.reject(
        problemError(
          404,
          `/api/v1/coach/conversations/${conversationId}`,
          `Conversation ${conversationId} not found.`,
        ),
      );
    }
    conv.title = validated.title;
    conv.updated_at = new Date().toISOString();
    return Promise.resolve(toConversationSummary(conv));
  }

  deleteConversation(conversationId: string): Promise<void> {
    if (!this.conversations.has(conversationId)) {
      return Promise.reject(
        problemError(
          404,
          `/api/v1/coach/conversations/${conversationId}`,
          `Conversation ${conversationId} not found.`,
        ),
      );
    }
    this.conversations.delete(conversationId);
    return Promise.resolve();
  }

  private prepareTurn(
    conversationId: string,
    payload: SendCoachMessageRequest,
    signal?: AbortSignal,
  ): TurnContext {
    const validated = SendCoachMessageRequestSchema.parse(payload);
    const conv = this.conversations.get(conversationId);
    if (!conv) {
      throw problemError(
        404,
        `/api/v1/coach/conversations/${conversationId}/messages`,
        `Conversation ${conversationId} not found.`,
      );
    }
    if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');

    const userMsgId = `msg-${++this.seq}`;
    const assistantMsgId = `msg-${++this.seq}`;
    const userMessage: CoachMessage = {
      message_id: userMsgId,
      role: 'user',
      content: validated.content,
      tool_calls: [],
      proposal_cards: [],
      form_cues: [],
      usage: null,
      created_at: new Date().toISOString(),
    };
    conv.messages.push(userMessage);
    if (conv.messages.length === 1 && conv.title === 'New Coaching Thread') {
      conv.title = validated.content.slice(0, 48);
    }
    return {
      conversationId,
      conv,
      userMsgId,
      assistantMsgId,
      seq: this.seq,
      intent: classifyMockIntent(validated.content),
      prompt: validated.content,
      signal,
    };
  }

  async *streamMessage(
    conversationId: string,
    payload: SendCoachMessageRequest,
    streamOptions?: StreamCoachMessageOptions,
  ): AsyncGenerator<CoachSseEvent> {
    const turn = this.prepareTurn(conversationId, payload, streamOptions?.signal);
    const { includeCue, includeProposal } = resolveTurnFlags(turn.prompt, turn.intent);

    yield {
      type: 'meta',
      data: {
        conversation_id: conversationId,
        user_message_id: turn.userMsgId,
        assistant_message_id: turn.assistantMsgId,
        decision_layer: 'mock',
        intent: turn.intent,
        provider: 'mock',
        model: 'mock-coach-v1',
        correlation_id: `mock-corr-${turn.seq}`,
      },
    };

    const toolCalls = yield* this.emitToolCalls(turn, includeCue);
    const replyText = buildMockReplyText(includeProposal, includeCue);
    const chunks = tokenizeReply(replyText);
    for (const chunk of chunks) {
      await waitWithAbort(this.chunkDelayMs, turn.signal);
      yield { type: 'delta', data: { message_id: turn.assistantMsgId, text: chunk } };
    }

    const { proposalCards, formCues } = yield* this.emitTurnAttachments(
      turn,
      includeProposal,
      includeCue,
    );
    const usage = {
      provider: 'mock',
      model: 'mock-coach-v1',
      decision_layer: 'mock' as const,
      intent: turn.intent,
      input_tokens: 480,
      output_tokens: chunks.length * 2,
      estimated_cost_usd: 0,
    };
    const now = new Date().toISOString();
    turn.conv.messages.push({
      message_id: turn.assistantMsgId,
      role: 'assistant',
      content: replyText,
      tool_calls: toolCalls,
      proposal_cards: proposalCards,
      form_cues: formCues,
      usage,
      created_at: now,
    });
    turn.conv.updated_at = now;

    yield {
      type: 'done',
      data: {
        conversation_id: conversationId,
        assistant_message_id: turn.assistantMsgId,
        finish_reason: 'stop',
        safety_verified: true,
        usage,
      },
    };
  }

  acceptProposal(
    conversationId: string,
    proposalId: string,
    payload: AcceptCoachProposalRequest = {},
  ): Promise<AcceptCoachProposalResponse> {
    const validated = AcceptCoachProposalRequestSchema.parse(payload);
    const resolved = this.resolveDecidableProposal(conversationId, proposalId, 'accept');
    if (resolved instanceof ApiProblemError) return Promise.reject(resolved);

    const updated = this.commitProposalDecision(
      resolved.conv,
      resolved.existing,
      'accepted',
      validated.note ?? 'Accepted in coach chat.',
    );
    return Promise.resolve({
      conversation_id: conversationId,
      proposal: structuredClone(updated),
      updated_plan_ids: [...updated.affected_plan_ids],
      updated_session_ids: updated.diffs
        .map((d) => d.session_id)
        .filter((id): id is string => typeof id === 'string'),
    });
  }

  dismissProposal(
    conversationId: string,
    proposalId: string,
    payload: DismissCoachProposalRequest = {},
  ): Promise<DismissCoachProposalResponse> {
    const validated = DismissCoachProposalRequestSchema.parse(payload);
    const resolved = this.resolveDecidableProposal(conversationId, proposalId, 'dismiss');
    if (resolved instanceof ApiProblemError) return Promise.reject(resolved);

    const updated = this.commitProposalDecision(
      resolved.conv,
      resolved.existing,
      'dismissed',
      validated.reason ?? 'Dismissed in coach chat.',
    );
    return Promise.resolve({
      conversation_id: conversationId,
      proposal: structuredClone(updated),
    });
  }
}

/**
 * Creates a deterministic seeded `CoachApi` mock double for `VITE_API_MODE=mock` and unit tests.
 * Streams token-by-token replies, scoped tool call chips, inline proposals, and safe YouTube form cues.
 */
export function createMockCoachApi(options: MockCoachApiOptions = {}): CoachApi {
  return new MockCoachApi(options);
}
