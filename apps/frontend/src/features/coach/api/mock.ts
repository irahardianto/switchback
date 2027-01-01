import { ApiProblemError } from '@/lib/apiClient';
import {
  AcceptCoachProposalRequestSchema,
  CreateConversationRequestSchema,
  DismissCoachProposalRequestSchema,
  SendCoachMessageRequestSchema,
  UpdateConversationRequestSchema,
  YOUTUBE_SEARCH_PREFIX,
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

/** Options for configuring deterministic mock Coach streaming timing. */
export interface MockCoachApiOptions {
  readonly chunkDelayMs?: number;
}

function buildSafeYoutubeSearchUrl(query: string): string {
  const encoded = encodeURIComponent(query.trim()).replace(
    /[!'()*]/g,
    (ch) => `%${ch.charCodeAt(0).toString(16).toUpperCase()}`,
  );
  return `${YOUTUBE_SEARCH_PREFIX}${encoded}`;
}

function notFoundError(instance: string, detail: string): ApiProblemError {
  return new ApiProblemError({
    status: 404,
    problemType: 'urn:switchback:problem:not-found',
    title: 'Not Found',
    detail,
    instance,
    correlationId: 'mock-coach-404',
  });
}

function conflictError(instance: string, detail: string): ApiProblemError {
  return new ApiProblemError({
    status: 409,
    problemType: 'urn:switchback:problem:conflict',
    title: 'Conflict',
    detail,
    instance,
    correlationId: 'mock-coach-409',
  });
}

function createInitialProposal(): ProposalResponse {
  return {
    proposal_id: 'prop-001',
    status: 'pending',
    trigger: 'sync',
    severity: 'caution',
    title: "Swap today's threshold run for Easy Zone 2",
    situational_brief:
      'Overnight HRV dropped -19.2% below your 30-day baseline (47.2 vs 58.4 ms), sleep was 5.3h (4.6h 7-day debt), and ACWR reached 1.42 after yesterday’s red-eye flight.',
    rationale:
      'Moving Threshold Intervals to Saturday protects your Primary Half Marathon plan while keeping today aerobic.',
    recommended_action: 'downgrade_today',
    decision_layer: 'mock',
    risk_scores: {
      overtraining_risk: 0.78,
      missed_key_session: 0.12,
      schedule_conflict: 0.22,
      confidence: 0.86,
    },
    affected_plan_ids: ['plan-hm-2027', 'plan-z2-strength'],
    diffs: [
      {
        diff_id: 'diff-1',
        operation: 'modify_session',
        plan_id: 'plan-hm-2027',
        plan_priority: 'primary',
        session_id: 'sess-045',
        before: {
          date: '2026-12-31',
          title: 'Threshold Intervals 3x10m',
          intensity: 'threshold',
          planned_duration_min: 55,
          planned_load: 62,
        },
        after: {
          date: '2026-12-31',
          title: 'Easy Aerobic Zone 2',
          intensity: 'easy',
          planned_duration_min: 35,
          planned_load: 26,
        },
      },
      {
        diff_id: 'diff-2',
        operation: 'scale_load',
        plan_id: 'plan-z2-strength',
        plan_priority: 'supporting',
        session_id: 'sess-203',
        before: {
          date: '2026-12-31',
          title: 'Core & Posterior Durability',
          intensity: 'strength',
          planned_duration_min: 45,
          planned_load: 22,
        },
        after: {
          date: '2026-12-31',
          title: 'Mobility & Hip Activation Trim',
          intensity: 'recovery',
          planned_duration_min: 25,
          planned_load: 12,
        },
      },
    ],
    escalated_conversation_id: 'conv-8821',
    decision_note: null,
    decided_at: null,
    expires_at: '2027-01-01T10:59:59Z',
    created_at: '2026-12-31T08:10:03Z',
    updated_at: '2026-12-31T08:10:03Z',
  };
}

function createInitialConversations(): ConversationDetailResponse[] {
  const initialProposal = createInitialProposal();
  return [
    {
      conversation_id: 'conv-8821',
      title: 'Adjusting threshold week after travel',
      proposal_id: 'prop-001',
      plan_id: 'plan-hm-2027',
      messages: [
        {
          message_id: 'msg-001',
          role: 'user',
          content: 'Why should I skip threshold intervals today?',
          tool_calls: [],
          proposal_cards: [],
          form_cues: [],
          usage: null,
          created_at: '2026-12-31T08:20:05Z',
        },
        {
          message_id: 'msg-002',
          role: 'assistant',
          content:
            'Your overnight **HRV is 47.2 ms** (`-19.2%` vs your 30-day baseline of 58.4 ms) and **ACWR sits at 1.42** after yesterday’s travel.\n\n- Swapping today to **35m Easy Zone 2** preserves aerobic stimulus without digging deeper into fatigue.\n- Moving threshold to **Saturday** lets you hit the full `3x10m` session with higher quality.',
          tool_calls: [
            {
              tool_call_id: 'tc-1',
              name: 'get_readiness_summary',
              status: 'completed',
              summary: 'Score 52 (caution), HRV -19.2%, ACWR 1.42',
            },
            {
              tool_call_id: 'tc-2',
              name: 'lookup_form_cues',
              status: 'completed',
              summary: 'Loaded hip hinge mobility cues',
            },
          ],
          proposal_cards: [initialProposal],
          form_cues: [
            {
              exercise: 'Hip Hinge Mobility Drill',
              cues: [
                'Maintain neutral lumbar spine throughout the hinge',
                'Drive hips smoothly backward without knee collapse',
                'Complete 2 sets x 8 slow reps before lacing up',
              ],
              youtube_search_url: buildSafeYoutubeSearchUrl('hip hinge mobility drill runners'),
            },
          ],
          usage: {
            provider: 'mock',
            model: 'mock-coach-v1',
            decision_layer: 'mock',
            intent: 'explain_adjustment',
            input_tokens: 412,
            output_tokens: 186,
            estimated_cost_usd: 0,
          },
          created_at: '2026-12-31T08:20:08Z',
        },
      ],
      created_at: '2026-12-31T08:20:00Z',
      updated_at: '2026-12-31T08:20:08Z',
    },
    {
      conversation_id: 'conv-8820',
      title: 'Base build pacing & Zone 2 targets',
      proposal_id: null,
      plan_id: 'plan-hm-2027',
      messages: [
        {
          message_id: 'msg-010',
          role: 'user',
          content: 'What heart rate ceiling should I hold on easy Zone 2 runs?',
          tool_calls: [],
          proposal_cards: [],
          form_cues: [],
          usage: null,
          created_at: '2026-12-29T16:10:00Z',
        },
        {
          message_id: 'msg-011',
          role: 'assistant',
          content:
            'Keep your aerobic runs anchored between **125–145 bpm** (Zone 2). On fatigued mornings, cap effort at `138 bpm` even if pace drifts 10–15 sec/km slower.',
          tool_calls: [
            {
              tool_call_id: 'tc-10',
              name: 'get_readiness_summary',
              status: 'completed',
              summary: 'Zone 2 ceiling 145 bpm · Aerobic base phase',
            },
          ],
          proposal_cards: [],
          form_cues: [],
          usage: {
            provider: 'mock',
            model: 'mock-coach-v1',
            decision_layer: 'mock',
            intent: 'general_qa',
            input_tokens: 245,
            output_tokens: 92,
            estimated_cost_usd: 0,
          },
          created_at: '2026-12-29T16:10:03Z',
        },
      ],
      created_at: '2026-12-29T16:09:50Z',
      updated_at: '2026-12-29T16:10:03Z',
    },
  ];
}

function classifyMockIntent(prompt: string): CoachIntent {
  const lower = prompt.toLowerCase();
  if (
    lower.includes('form') ||
    lower.includes('glute') ||
    lower.includes('drill') ||
    lower.includes('cadence')
  ) {
    return 'form_guidance';
  }
  if (
    lower.includes('swap') ||
    lower.includes('adjust') ||
    lower.includes('downgrade') ||
    lower.includes('travel')
  ) {
    return 'modify_plan';
  }
  if (lower.includes('build') && lower.includes('plan')) {
    return 'create_plan';
  }
  if (lower.includes('hrv') || lower.includes('sleep') || lower.includes('readiness')) {
    return 'recovery_triage';
  }
  return 'general_qa';
}

function tokenizeReply(text: string): string[] {
  const parts = text.match(/\S+\s*/g);
  return parts ?? [text];
}

function waitWithAbort(ms: number, signal?: AbortSignal): Promise<void> {
  if (ms <= 0) {
    if (signal?.aborted) {
      return Promise.reject(new DOMException('Aborted', 'AbortError'));
    }
    return Promise.resolve();
  }
  return new Promise((resolve, reject) => {
    if (signal?.aborted) {
      reject(new DOMException('Aborted', 'AbortError'));
      return;
    }
    const timer = setTimeout(() => {
      signal?.removeEventListener('abort', onAbort);
      resolve();
    }, ms);
    const onAbort = (): void => {
      clearTimeout(timer);
      reject(new DOMException('Aborted', 'AbortError'));
    };
    signal?.addEventListener('abort', onAbort, { once: true });
  });
}

function toSummary(conv: ConversationDetailResponse): ConversationSummary {
  const lastMsg = conv.messages.at(-1);
  const preview = lastMsg ? lastMsg.content.slice(0, 88) : null;
  return {
    conversation_id: conv.conversation_id,
    title: conv.title,
    proposal_id: conv.proposal_id,
    plan_id: conv.plan_id,
    message_count: conv.messages.length,
    last_message_preview: preview,
    created_at: conv.created_at,
    updated_at: conv.updated_at,
  };
}

/**
 * Creates a deterministic seeded `CoachApi` mock double for `VITE_API_MODE=mock` and unit tests.
 * Streams token-by-token replies, scoped tool call chips, inline proposals, and safe YouTube form cues.
 */
export function createMockCoachApi(options: MockCoachApiOptions = {}): CoachApi {
  const chunkDelayMs = options.chunkDelayMs ?? 10;
  const conversations = new Map<string, ConversationDetailResponse>();
  const proposals = new Map<string, ProposalResponse>();
  let seq = 100;

  for (const conv of createInitialConversations()) {
    conversations.set(conv.conversation_id, structuredClone(conv));
    for (const msg of conv.messages) {
      for (const prop of msg.proposal_cards) {
        proposals.set(prop.proposal_id, structuredClone(prop));
      }
    }
  }

  return {
    listConversations(params?: ListConversationsParams): Promise<ConversationListResponse> {
      const limit = Math.min(Math.max(params?.limit ?? 20, 1), 100);
      const sorted = Array.from(conversations.values())
        .map(toSummary)
        .sort((a, b) => b.updated_at.localeCompare(a.updated_at));
      const slice = sorted.slice(0, limit);
      return Promise.resolve({
        items: slice,
        next_cursor: null,
        has_more: sorted.length > limit,
        total_count: sorted.length,
      });
    },

    createConversation(
      payload: CreateConversationRequest = {},
    ): Promise<ConversationDetailResponse> {
      const validated = CreateConversationRequestSchema.parse(payload);
      seq += 1;
      const now = new Date().toISOString();
      const created: ConversationDetailResponse = {
        conversation_id: `conv-${seq}`,
        title: validated.title ?? 'New Coaching Thread',
        proposal_id: validated.proposal_id ?? null,
        plan_id: validated.plan_id ?? null,
        messages: [],
        created_at: now,
        updated_at: now,
      };
      conversations.set(created.conversation_id, created);
      return Promise.resolve(structuredClone(created));
    },

    getConversation(conversationId: string): Promise<ConversationDetailResponse> {
      const conv = conversations.get(conversationId);
      if (!conv) {
        return Promise.reject(
          notFoundError(
            `/api/v1/coach/conversations/${conversationId}`,
            `Conversation ${conversationId} not found.`,
          ),
        );
      }
      return Promise.resolve(structuredClone(conv));
    },

    updateConversation(
      conversationId: string,
      payload: UpdateConversationRequest,
    ): Promise<ConversationSummary> {
      const validated = UpdateConversationRequestSchema.parse(payload);
      const conv = conversations.get(conversationId);
      if (!conv) {
        return Promise.reject(
          notFoundError(
            `/api/v1/coach/conversations/${conversationId}`,
            `Conversation ${conversationId} not found.`,
          ),
        );
      }
      conv.title = validated.title;
      conv.updated_at = new Date().toISOString();
      return Promise.resolve(toSummary(conv));
    },

    deleteConversation(conversationId: string): Promise<void> {
      if (!conversations.has(conversationId)) {
        return Promise.reject(
          notFoundError(
            `/api/v1/coach/conversations/${conversationId}`,
            `Conversation ${conversationId} not found.`,
          ),
        );
      }
      conversations.delete(conversationId);
      return Promise.resolve();
    },

    async *streamMessage(
      conversationId: string,
      payload: SendCoachMessageRequest,
      streamOptions?: StreamCoachMessageOptions,
    ): AsyncGenerator<CoachSseEvent> {
      const signal = streamOptions?.signal;
      const validated = SendCoachMessageRequestSchema.parse(payload);
      const conv = conversations.get(conversationId);
      if (!conv) {
        throw notFoundError(
          `/api/v1/coach/conversations/${conversationId}/messages`,
          `Conversation ${conversationId} not found.`,
        );
      }

      if (signal?.aborted) {
        throw new DOMException('Aborted', 'AbortError');
      }

      seq += 1;
      const userMsgId = `msg-${seq}`;
      seq += 1;
      const assistantMsgId = `msg-${seq}`;
      const intent = classifyMockIntent(validated.content);
      const correlationId = `mock-corr-${seq}`;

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

      yield {
        type: 'meta',
        data: {
          conversation_id: conversationId,
          user_message_id: userMsgId,
          assistant_message_id: assistantMsgId,
          decision_layer: 'mock',
          intent,
          provider: 'mock',
          model: 'mock-coach-v1',
          correlation_id: correlationId,
        },
      };

      const toolCalls: CoachToolCall[] = [];
      const readinessCallId = `tc-${seq}-1`;
      yield {
        type: 'tool_call',
        data: {
          tool_call_id: readinessCallId,
          name: 'get_readiness_summary',
          status: 'started',
          summary: null,
        },
      };
      await waitWithAbort(chunkDelayMs, signal);

      const readinessCompleted: CoachToolCall = {
        tool_call_id: readinessCallId,
        name: 'get_readiness_summary',
        status: 'completed',
        summary: 'Readiness 52 (caution) · HRV 47.2 ms · ACWR 1.42',
      };
      toolCalls.push(readinessCompleted);
      yield { type: 'tool_call', data: readinessCompleted };

      const lowerPrompt = validated.content.toLowerCase();
      const includeCue =
        intent === 'form_guidance' ||
        lowerPrompt.includes('glute') ||
        lowerPrompt.includes('drill');
      const includeProposal =
        intent === 'modify_plan' ||
        intent === 'create_plan' ||
        lowerPrompt.includes('swap') ||
        lowerPrompt.includes('adjust');

      if (includeCue) {
        const cueCallId = `tc-${seq}-2`;
        const cueCompleted: CoachToolCall = {
          tool_call_id: cueCallId,
          name: 'lookup_form_cues',
          status: 'completed',
          summary: 'Single-Leg Glute Bridge activation cues',
        };
        toolCalls.push(cueCompleted);
        yield { type: 'tool_call', data: cueCompleted };
      }

      let replyText =
        'Based on your **7-day HRV trend (`47.2 ms`, -19.2% vs baseline)** and elevated `1.42` ACWR, prioritize low-strain aerobic work today.\n\n- Keep heart rate under `145 bpm` (Zone 2).\n- Reassess morning HRV before scheduling high-intensity threshold work.';

      if (includeProposal && includeCue) {
        replyText =
          'Your recovery markers show elevated strain (`ACWR 1.42`, sleep `5h 18m`). I drafted an inline swap to **Easy Aerobic Zone 2 (35m)** and added a **Single-Leg Glute Bridge** activation sequence below.';
      } else if (includeProposal) {
        replyText =
          'Given your `52` caution readiness score, shifting intensity keeps your **Half Marathon** build on track without compounding fatigue. Review the proposed before/after session diff below.';
      } else if (includeCue) {
        replyText =
          'Keep your cadence crisp at **174–178 spm** and prime posterior-chain stability before easy mileage with this quick glute activation drill.';
      }

      const chunks = tokenizeReply(replyText);
      for (const chunk of chunks) {
        await waitWithAbort(chunkDelayMs, signal);
        yield {
          type: 'delta',
          data: {
            message_id: assistantMsgId,
            text: chunk,
          },
        };
      }

      const proposalCards: ProposalResponse[] = [];
      if (includeProposal) {
        seq += 1;
        const propId = `prop-${seq}`;
        const now = new Date().toISOString();
        const proposal: ProposalResponse = {
          ...createInitialProposal(),
          proposal_id: propId,
          trigger: 'coach',
          escalated_conversation_id: conversationId,
          created_at: now,
          updated_at: now,
        };
        proposals.set(propId, structuredClone(proposal));
        proposalCards.push(proposal);
        yield {
          type: 'proposal_card',
          data: {
            message_id: assistantMsgId,
            proposal,
          },
        };
      }

      const formCues: CoachFormCue[] = [];
      if (includeCue) {
        const cue: CoachFormCue = {
          exercise: 'Single-Leg Glute Bridge',
          cues: [
            'Press through full heel without arching lower back',
            'Hold level pelvis for 2s at top',
            '2 sets x 10 reps per side before easy run',
          ],
          youtube_search_url: buildSafeYoutubeSearchUrl('single leg glute bridge running form'),
        };
        formCues.push(cue);
        yield {
          type: 'form_cue',
          data: {
            message_id: assistantMsgId,
            ...cue,
          },
        };
      }

      const usage = {
        provider: 'mock',
        model: 'mock-coach-v1',
        decision_layer: 'mock' as const,
        intent,
        input_tokens: 480,
        output_tokens: chunks.length * 2,
        estimated_cost_usd: 0,
      };

      const now = new Date().toISOString();
      const assistantMessage: CoachMessage = {
        message_id: assistantMsgId,
        role: 'assistant',
        content: replyText,
        tool_calls: toolCalls,
        proposal_cards: proposalCards,
        form_cues: formCues,
        usage,
        created_at: now,
      };
      conv.messages.push(assistantMessage);
      conv.updated_at = now;

      yield {
        type: 'done',
        data: {
          conversation_id: conversationId,
          assistant_message_id: assistantMsgId,
          finish_reason: 'stop',
          safety_verified: true,
          usage,
        },
      };
    },

    acceptProposal(
      conversationId: string,
      proposalId: string,
      payload: AcceptCoachProposalRequest = {},
    ): Promise<AcceptCoachProposalResponse> {
      const validated = AcceptCoachProposalRequestSchema.parse(payload);
      const conv = conversations.get(conversationId);
      if (!conv) {
        return Promise.reject(
          notFoundError(
            `/api/v1/coach/conversations/${conversationId}/proposals/${proposalId}/accept`,
            `Conversation ${conversationId} not found.`,
          ),
        );
      }
      const existing = proposals.get(proposalId);
      if (!existing) {
        return Promise.reject(
          notFoundError(
            `/api/v1/coach/conversations/${conversationId}/proposals/${proposalId}/accept`,
            `Proposal ${proposalId} not found.`,
          ),
        );
      }
      if (existing.status !== 'pending' && existing.status !== 'escalated') {
        return Promise.reject(
          conflictError(
            `/api/v1/coach/conversations/${conversationId}/proposals/${proposalId}/accept`,
            `Proposal ${proposalId} is already ${existing.status}.`,
          ),
        );
      }

      const now = new Date().toISOString();
      const updated: ProposalResponse = {
        ...existing,
        status: 'accepted',
        decision_note: validated.note ?? 'Accepted in coach chat.',
        decided_at: now,
        updated_at: now,
      };
      proposals.set(proposalId, structuredClone(updated));

      for (const msg of conv.messages) {
        msg.proposal_cards = msg.proposal_cards.map((card) =>
          card.proposal_id === proposalId ? structuredClone(updated) : card,
        );
      }

      return Promise.resolve({
        conversation_id: conversationId,
        proposal: structuredClone(updated),
        updated_plan_ids: [...updated.affected_plan_ids],
        updated_session_ids: updated.diffs
          .map((d) => d.session_id)
          .filter((id): id is string => typeof id === 'string'),
      });
    },

    dismissProposal(
      conversationId: string,
      proposalId: string,
      payload: DismissCoachProposalRequest = {},
    ): Promise<DismissCoachProposalResponse> {
      const validated = DismissCoachProposalRequestSchema.parse(payload);
      const conv = conversations.get(conversationId);
      if (!conv) {
        return Promise.reject(
          notFoundError(
            `/api/v1/coach/conversations/${conversationId}/proposals/${proposalId}/dismiss`,
            `Conversation ${conversationId} not found.`,
          ),
        );
      }
      const existing = proposals.get(proposalId);
      if (!existing) {
        return Promise.reject(
          notFoundError(
            `/api/v1/coach/conversations/${conversationId}/proposals/${proposalId}/dismiss`,
            `Proposal ${proposalId} not found.`,
          ),
        );
      }
      if (existing.status !== 'pending' && existing.status !== 'escalated') {
        return Promise.reject(
          conflictError(
            `/api/v1/coach/conversations/${conversationId}/proposals/${proposalId}/dismiss`,
            `Proposal ${proposalId} is already ${existing.status}.`,
          ),
        );
      }

      const now = new Date().toISOString();
      const updated: ProposalResponse = {
        ...existing,
        status: 'dismissed',
        decision_note: validated.reason ?? 'Dismissed in coach chat.',
        decided_at: now,
        updated_at: now,
      };
      proposals.set(proposalId, structuredClone(updated));

      for (const msg of conv.messages) {
        msg.proposal_cards = msg.proposal_cards.map((card) =>
          card.proposal_id === proposalId ? structuredClone(updated) : card,
        );
      }

      return Promise.resolve({
        conversation_id: conversationId,
        proposal: structuredClone(updated),
      });
    },
  };
}
