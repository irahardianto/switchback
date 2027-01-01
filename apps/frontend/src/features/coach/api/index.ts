import type { InjectionKey } from 'vue';
import type { ApiClient } from '@/lib/apiClient';
import type {
  AcceptCoachProposalRequest,
  AcceptCoachProposalResponse,
  CoachSseEvent,
  ConversationDetailResponse,
  ConversationListResponse,
  ConversationSummary,
  CreateConversationRequest,
  DismissCoachProposalRequest,
  DismissCoachProposalResponse,
  SendCoachMessageRequest,
  UpdateConversationRequest,
} from '../types';
import { createBackendCoachApi } from './backend';
import { createMockCoachApi } from './mock';

/** Query options for listing Coach conversations. */
export interface ListConversationsParams {
  readonly limit?: number;
  readonly cursor?: string | null;
}

/** Options for streaming a Coach message turn. */
export interface StreamCoachMessageOptions {
  readonly signal?: AbortSignal;
}

/** Abstract AI Coach REST & SSE streaming API contract. */
export interface CoachApi {
  listConversations(params?: ListConversationsParams): Promise<ConversationListResponse>;
  createConversation(payload?: CreateConversationRequest): Promise<ConversationDetailResponse>;
  getConversation(conversationId: string): Promise<ConversationDetailResponse>;
  updateConversation(
    conversationId: string,
    payload: UpdateConversationRequest,
  ): Promise<ConversationSummary>;
  deleteConversation(conversationId: string): Promise<void>;
  streamMessage(
    conversationId: string,
    payload: SendCoachMessageRequest,
    options?: StreamCoachMessageOptions,
  ): AsyncGenerator<CoachSseEvent>;
  acceptProposal(
    conversationId: string,
    proposalId: string,
    payload?: AcceptCoachProposalRequest,
  ): Promise<AcceptCoachProposalResponse>;
  dismissProposal(
    conversationId: string,
    proposalId: string,
    payload?: DismissCoachProposalRequest,
  ): Promise<DismissCoachProposalResponse>;
}

/** Vue dependency injection key for `CoachApi`. */
export const COACH_API_KEY: InjectionKey<CoachApi> = Symbol('switchback:coach-api');

/**
 * Creates the configured `CoachApi` implementation based on `VITE_API_MODE`.
 *
 * @param mode - `'backend'` for live REST/SSE or `'mock'` for deterministic seeded streaming.
 * @param client - Shared `ApiClient` instance used by the backend adapter.
 */
export function createCoachApi(mode: 'backend' | 'mock', client: ApiClient): CoachApi {
  if (mode === 'mock') {
    return createMockCoachApi();
  }
  return createBackendCoachApi(client);
}
