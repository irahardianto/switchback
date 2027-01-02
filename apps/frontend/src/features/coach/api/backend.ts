import type { ApiClient } from '@/lib/apiClient';
import { parseCoachSseEvent } from '../sseParser';
import {
  AcceptCoachProposalRequestSchema,
  AcceptCoachProposalResponseSchema,
  ConversationDetailResponseSchema,
  ConversationListResponseSchema,
  ConversationSummarySchema,
  CreateConversationRequestSchema,
  DismissCoachProposalRequestSchema,
  DismissCoachProposalResponseSchema,
  SendCoachMessageRequestSchema,
  UpdateConversationRequestSchema,
} from '../types';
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
import type { CoachApi, ListConversationsParams, StreamCoachMessageOptions } from './index';

const COACH_STREAM_TIMEOUT_MS = 55_000;

function buildListConversationsQuery(params?: ListConversationsParams):
  | {
      query: Record<string, string | number>;
    }
  | undefined {
  const query: Record<string, string | number> = {};
  if (params?.limit !== undefined) {
    query['limit'] = params.limit;
  }
  if (params?.cursor) {
    query['cursor'] = params.cursor;
  }
  return Object.keys(query).length > 0 ? { query } : undefined;
}

class BackendCoachApi implements CoachApi {
  constructor(private readonly client: ApiClient) {}

  async listConversations(params?: ListConversationsParams): Promise<ConversationListResponse> {
    const data: unknown = await this.client.get(
      '/api/v1/coach/conversations',
      buildListConversationsQuery(params),
    );
    return ConversationListResponseSchema.parse(data);
  }

  async createConversation(
    payload: CreateConversationRequest = {},
  ): Promise<ConversationDetailResponse> {
    const validated = CreateConversationRequestSchema.parse(payload);
    const data: unknown = await this.client.post('/api/v1/coach/conversations', validated);
    return ConversationDetailResponseSchema.parse(data);
  }

  async getConversation(conversationId: string): Promise<ConversationDetailResponse> {
    const id = encodeURIComponent(conversationId);
    const data: unknown = await this.client.get(`/api/v1/coach/conversations/${id}`);
    return ConversationDetailResponseSchema.parse(data);
  }

  async updateConversation(
    conversationId: string,
    payload: UpdateConversationRequest,
  ): Promise<ConversationSummary> {
    const id = encodeURIComponent(conversationId);
    const validated = UpdateConversationRequestSchema.parse(payload);
    const data: unknown = await this.client.patch(`/api/v1/coach/conversations/${id}`, validated);
    return ConversationSummarySchema.parse(data);
  }

  async deleteConversation(conversationId: string): Promise<void> {
    const id = encodeURIComponent(conversationId);
    await this.client.delete(`/api/v1/coach/conversations/${id}`);
  }

  async *streamMessage(
    conversationId: string,
    payload: SendCoachMessageRequest,
    options?: StreamCoachMessageOptions,
  ): AsyncGenerator<CoachSseEvent> {
    const id = encodeURIComponent(conversationId);
    const validated = SendCoachMessageRequestSchema.parse(payload);
    const requestOptions = {
      timeoutMs: COACH_STREAM_TIMEOUT_MS,
      ...(options?.signal ? { signal: options.signal } : {}),
    };

    for await (const frame of this.client.openStream(
      `/api/v1/coach/conversations/${id}/messages`,
      validated,
      requestOptions,
    )) {
      const parsed = parseCoachSseEvent(frame);
      if (parsed.ok) {
        yield parsed.event;
      } else {
        yield {
          type: 'error',
          data: {
            code: 'invalid_sse_frame',
            message: `Coach stream received an invalid frame (${parsed.reason}: ${parsed.rawEvent || 'message'}): ${parsed.detail}`,
            correlation_id: frame.id ?? '',
            retryable: true,
          },
        };
      }
    }
  }

  async acceptProposal(
    conversationId: string,
    proposalId: string,
    payload: AcceptCoachProposalRequest = {},
  ): Promise<AcceptCoachProposalResponse> {
    const cid = encodeURIComponent(conversationId);
    const pid = encodeURIComponent(proposalId);
    const validated = AcceptCoachProposalRequestSchema.parse(payload);
    const data: unknown = await this.client.post(
      `/api/v1/coach/conversations/${cid}/proposals/${pid}/accept`,
      validated,
    );
    return AcceptCoachProposalResponseSchema.parse(data);
  }

  async dismissProposal(
    conversationId: string,
    proposalId: string,
    payload: DismissCoachProposalRequest = {},
  ): Promise<DismissCoachProposalResponse> {
    const cid = encodeURIComponent(conversationId);
    const pid = encodeURIComponent(proposalId);
    const validated = DismissCoachProposalRequestSchema.parse(payload);
    const data: unknown = await this.client.post(
      `/api/v1/coach/conversations/${cid}/proposals/${pid}/dismiss`,
      validated,
    );
    return DismissCoachProposalResponseSchema.parse(data);
  }
}

/**
 * Creates the production `CoachApi` adapter backed by `ApiClient` (`fetch` + `ReadableStream`
 * with `POST`, `Authorization: Bearer`, W3C `traceparent`, `x-correlation-id`, `AbortSignal`,
 * and RFC 7807 `ApiProblemError` handling) plus strict Zod boundary parsing.
 */
export function createBackendCoachApi(client: ApiClient): CoachApi {
  return new BackendCoachApi(client);
}
