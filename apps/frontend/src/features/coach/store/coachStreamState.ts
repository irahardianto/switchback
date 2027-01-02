import { ApiProblemError } from '@/lib/apiClient';
import type {
  CoachMessage,
  CoachSseEvent,
  CoachToolCall,
  ConversationDetailResponse,
  ConversationSummary,
  ProposalResponse,
} from '../types';

export function formatCoachError(err: unknown): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return 'Coach request failed. Please try again.';
}

export function isAbortError(err: unknown): boolean {
  return err instanceof DOMException && err.name === 'AbortError';
}

export function isPlaceholderEmpty(msg: CoachMessage | undefined): boolean {
  if (!msg) return false;
  const hasContent = msg.content !== '' || msg.tool_calls.length > 0;
  const hasCards = msg.proposal_cards.length > 0 || msg.form_cues.length > 0;
  return !hasContent && !hasCards;
}

export function upsertToolCall(list: CoachToolCall[], incoming: CoachToolCall): CoachToolCall[] {
  const idx = list.findIndex((item) => item.tool_call_id === incoming.tool_call_id);
  if (idx === -1) return [...list, incoming];
  return list.map((item, index) => (index === idx ? incoming : item));
}

export function replaceProposalInMessages(
  messages: CoachMessage[],
  updated: ProposalResponse,
): CoachMessage[] {
  return messages.map((msg) => {
    if (!msg.proposal_cards.some((p) => p.proposal_id === updated.proposal_id)) {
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

export function upsertSummarySorted(
  list: readonly ConversationSummary[],
  summary: ConversationSummary,
): ConversationSummary[] {
  const exists = list.some((item) => item.conversation_id === summary.conversation_id);
  if (!exists) return [summary, ...list];
  const updated = list.map((item) =>
    item.conversation_id === summary.conversation_id ? summary : item,
  );
  updated.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
  return updated;
}

export function makePendingMessagePair(
  userMsgId: string,
  assistantMsgId: string,
  content: string,
  now: string,
): [CoachMessage, CoachMessage] {
  const base = {
    tool_calls: [] as CoachToolCall[],
    proposal_cards: [] as ProposalResponse[],
    form_cues: [],
    usage: null,
    created_at: now,
  };
  return [
    { ...base, message_id: userMsgId, role: 'user', content },
    { ...base, message_id: assistantMsgId, role: 'assistant', content: '' },
  ];
}

export function renameMessageIds(
  conversation: ConversationDetailResponse,
  ids: { prevUserId: string; prevAssistantId: string; nextUserId: string; nextAssistantId: string },
): ConversationDetailResponse {
  return {
    ...conversation,
    messages: conversation.messages.map((msg) => {
      if (msg.message_id === ids.prevUserId) return { ...msg, message_id: ids.nextUserId };
      if (msg.message_id === ids.prevAssistantId) {
        return { ...msg, message_id: ids.nextAssistantId };
      }
      return msg;
    }),
  };
}

export function updateAssistantMessageById(
  conversation: ConversationDetailResponse,
  assistantMsgId: string,
  updater: (current: CoachMessage) => CoachMessage,
): ConversationDetailResponse {
  return {
    ...conversation,
    messages: conversation.messages.map((msg) =>
      msg.message_id === assistantMsgId ? updater(msg) : msg,
    ),
  };
}

export function upsertProposalCard(
  cards: readonly ProposalResponse[],
  incoming: ProposalResponse,
): ProposalResponse[] {
  const exists = cards.some((p) => p.proposal_id === incoming.proposal_id);
  if (!exists) return [...cards, incoming];
  return cards.map((p) => (p.proposal_id === incoming.proposal_id ? incoming : p));
}

export function reduceAssistantEvent(
  msg: CoachMessage,
  event: Extract<
    CoachSseEvent,
    { type: 'tool_call' | 'delta' | 'proposal_card' | 'form_cue' | 'done' }
  >,
): CoachMessage {
  switch (event.type) {
    case 'tool_call':
      return { ...msg, tool_calls: upsertToolCall(msg.tool_calls, event.data) };
    case 'delta':
      return { ...msg, content: msg.content + event.data.text };
    case 'proposal_card':
      return {
        ...msg,
        proposal_cards: upsertProposalCard(msg.proposal_cards, event.data.proposal),
      };
    case 'form_cue':
      return {
        ...msg,
        form_cues: [
          ...msg.form_cues,
          {
            exercise: event.data.exercise,
            cues: [...event.data.cues],
            youtube_search_url: event.data.youtube_search_url,
          },
        ],
      };
    case 'done':
      return { ...msg, usage: event.data.usage };
  }
}

export function buildSummaryAfterDone(
  conv: ConversationDetailResponse,
  convId: string,
  assistantMsgId: string,
  fallbackPrompt: string,
): ConversationSummary {
  const finalAssistant = conv.messages.find((m) => m.message_id === assistantMsgId);
  return {
    conversation_id: convId,
    title: conv.title,
    proposal_id: conv.proposal_id,
    plan_id: conv.plan_id,
    message_count: conv.messages.length,
    last_message_preview: finalAssistant
      ? finalAssistant.content.slice(0, 88)
      : fallbackPrompt.slice(0, 88),
    created_at: conv.created_at,
    updated_at: new Date().toISOString(),
  };
}
