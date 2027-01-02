import { describe, expect, it, vi } from 'vitest';
import { ApiProblemError, createApiClient } from '@/lib/apiClient';
import { createBackendCoachApi } from './backend';
import type { CoachSseEvent } from '../types';

function makeSseResponse(frames: readonly string[]): Response {
  const encoder = new TextEncoder();
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      for (const frame of frames) {
        controller.enqueue(encoder.encode(frame));
      }
      controller.close();
    },
  });
  return new Response(stream, {
    status: 200,
    headers: { 'Content-Type': 'text/event-stream; charset=utf-8' },
  });
}

describe('createBackendCoachApi', () => {
  it('streams SSE over POST fetch+ReadableStream with Bearer auth, traceparent, and x-correlation-id', async () => {
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValue(
        makeSseResponse([
          'event: meta\ndata: {"conversation_id":"conv-1","user_message_id":"u1","assistant_message_id":"a1","decision_layer":"jev","intent":"general_qa","provider":"gemini","model":"gemini-2.5-flash","correlation_id":"c1"}\n\n',
          'event: delta\ndata: {"message_id":"a1","text":"Steady Zone 2."}\n\n',
          'event: done\ndata: {"conversation_id":"conv-1","assistant_message_id":"a1","finish_reason":"stop","safety_verified":true,"usage":{"provider":"gemini","model":"gemini-2.5-flash","decision_layer":"jev","intent":"general_qa","input_tokens":50,"output_tokens":12,"estimated_cost_usd":0.0001}}\n\n',
        ]),
      );

    const client = createApiClient({
      baseUrl: 'http://localhost:8080',
      getAccessToken: () => 'firebase-jwt-xyz',
      fetchImpl: fetchMock,
    });
    const api = createBackendCoachApi(client);

    const events: CoachSseEvent[] = [];
    for await (const ev of api.streamMessage('conv-1', { content: 'How should I pace today?' })) {
      events.push(ev);
    }

    expect(events).toHaveLength(3);
    expect(events[1]).toEqual({
      type: 'delta',
      data: { message_id: 'a1', text: 'Steady Zone 2.' },
    });

    const call = fetchMock.mock.calls[0];
    expect(call?.[0]).toBe('http://localhost:8080/api/v1/coach/conversations/conv-1/messages');
    expect(call?.[1]?.method).toBe('POST');
    const headers = new Headers(call?.[1]?.headers);
    expect(headers.get('Authorization')).toBe('Bearer firebase-jwt-xyz');
    expect(headers.get('Accept')).toBe('text/event-stream');
    expect(headers.get('traceparent')).toMatch(/^00-[0-9a-f]{32}-[0-9a-f]{16}-01$/);
    expect(headers.get('x-correlation-id')).toBeTruthy();
  });

  it('surfaces RFC 7807 problem+json errors cleanly as ApiProblemError', async () => {
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(
        JSON.stringify({
          type: 'urn:switchback:problem:rate-limited',
          title: 'Too Many Requests',
          status: 429,
          detail: 'Coach stream rate limit exceeded.',
          instance: '/api/v1/coach/conversations/conv-1/messages',
          correlation_id: 'corr-429',
          errors: [],
        }),
        {
          status: 429,
          headers: {
            'Content-Type': 'application/problem+json',
            'retry-after': '30',
          },
        },
      ),
    );

    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'tok',
      fetchImpl: fetchMock,
    });
    const api = createBackendCoachApi(client);

    let caught: unknown;
    try {
      for await (const _ of api.streamMessage('conv-1', { content: 'Hello' })) {
        // no-op
      }
    } catch (err: unknown) {
      caught = err;
    }

    expect(caught).toBeInstanceOf(ApiProblemError);
    if (caught instanceof ApiProblemError) {
      expect(caught.status).toBe(429);
      expect(caught.retryAfterSecs).toBe(30);
      expect(caught.correlationId).toBe('corr-429');
    }
  });

  it('propagates AbortSignal cancellation during stream request', async () => {
    const controller = new AbortController();
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((_url, init) => {
      return new Promise((_resolve, reject) => {
        if (init?.signal?.aborted) {
          reject(new DOMException('Aborted', 'AbortError'));
          return;
        }
        init?.signal?.addEventListener('abort', () => {
          reject(new DOMException('Aborted', 'AbortError'));
        });
      });
    });

    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'tok',
      fetchImpl: fetchMock,
    });
    const api = createBackendCoachApi(client);

    controller.abort();
    let caught: unknown;
    try {
      for await (const _ of api.streamMessage(
        'conv-1',
        { content: 'Cancel me' },
        { signal: controller.signal },
      )) {
        // no-op
      }
    } catch (err: unknown) {
      caught = err;
    }

    expect(caught).toBeInstanceOf(DOMException);
    expect((caught as DOMException).name).toBe('AbortError');
  });

  it('rejects empty prompt before opening network stream', async () => {
    const fetchMock = vi.fn<typeof fetch>();
    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'tok',
      fetchImpl: fetchMock,
    });
    const api = createBackendCoachApi(client);

    await expect(async () => {
      for await (const _ of api.streamMessage('conv-1', { content: '   ' })) {
        // no-op
      }
    }).rejects.toThrow(/cannot be empty/i);
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('validates conversation list and proposal accept responses via Zod', async () => {
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(
        JSON.stringify({
          items: [
            {
              conversation_id: 'conv-1',
              title: 'Recovery check',
              proposal_id: null,
              plan_id: null,
              message_count: 2,
              last_message_preview: 'Keep Z2 easy',
              created_at: '2026-12-31T08:00:00Z',
              updated_at: '2026-12-31T08:05:00Z',
            },
          ],
          next_cursor: null,
          has_more: false,
          total_count: 1,
        }),
        { status: 200, headers: { 'Content-Type': 'application/json' } },
      ),
    );

    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'tok',
      fetchImpl: fetchMock,
    });
    const api = createBackendCoachApi(client);

    const list = await api.listConversations({ limit: 10 });
    expect(list.items).toHaveLength(1);
    expect(list.items[0]?.conversation_id).toBe('conv-1');
  });

  it('emits synthetic invalid_sse_frame error events instead of silently dropping malformed or schema-drifted frames', async () => {
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValue(
        makeSseResponse([
          'event: delta\nid: evt-bad-json\ndata: {"message_id":"a1","text":\n\n',
          'event: delta\nid: evt-bad-schema\ndata: {"unexpected":true}\n\n',
        ]),
      );

    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'tok',
      fetchImpl: fetchMock,
    });
    const api = createBackendCoachApi(client);

    const events: CoachSseEvent[] = [];
    for await (const ev of api.streamMessage('conv-1', { content: 'Check frames' })) {
      events.push(ev);
    }

    expect(events).toHaveLength(2);
    expect(events[0]).toMatchObject({
      type: 'error',
      data: {
        code: 'invalid_sse_frame',
        correlation_id: 'evt-bad-json',
        retryable: true,
      },
    });
    expect(events[1]).toMatchObject({
      type: 'error',
      data: {
        code: 'invalid_sse_frame',
        correlation_id: 'evt-bad-schema',
        retryable: true,
      },
    });
  });

  it('covers conversation CRUD and inline proposal accept/dismiss endpoints', async () => {
    const { createMockCoachApi } = await import('./mock');
    const mockApi = createMockCoachApi();
    const list = await mockApi.listConversations();
    const first = list.items[0];
    if (!first) throw new Error('Expected seeded conversation');
    const detail = await mockApi.getConversation(first.conversation_id);
    const jsonHeaders = { 'Content-Type': 'application/json' };
    const { createMockProposalsApi } = await import('@/features/proposals/api/mock');
    const propList = await createMockProposalsApi().listProposals();
    const sampleProposal = propList.items[0];
    if (!sampleProposal) throw new Error('Expected seeded proposal');
    const proposalAccepted = {
      conversation_id: first.conversation_id,
      proposal: { ...sampleProposal, status: 'accepted' as const },
      updated_plan_ids: [...sampleProposal.affected_plan_ids],
      updated_session_ids: ['sess-1'],
    };
    const proposalDismissed = {
      conversation_id: first.conversation_id,
      proposal: { ...sampleProposal, status: 'dismissed' as const },
    };

    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(
        new Response(JSON.stringify(list), { status: 200, headers: jsonHeaders }),
      )
      .mockResolvedValueOnce(
        new Response(JSON.stringify(detail), { status: 201, headers: jsonHeaders }),
      )
      .mockResolvedValueOnce(
        new Response(JSON.stringify(detail), { status: 200, headers: jsonHeaders }),
      )
      .mockResolvedValueOnce(
        new Response(JSON.stringify({ ...first, title: 'Renamed' }), {
          status: 200,
          headers: jsonHeaders,
        }),
      )
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(
        new Response(JSON.stringify(proposalAccepted), { status: 200, headers: jsonHeaders }),
      )
      .mockResolvedValueOnce(
        new Response(JSON.stringify(proposalDismissed), { status: 200, headers: jsonHeaders }),
      );

    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'tok',
      fetchImpl: fetchMock,
    });
    const api = createBackendCoachApi(client);

    await api.listConversations({ cursor: 'cur-1' });
    await expect(api.createConversation({ title: first.title })).resolves.toMatchObject({
      conversation_id: first.conversation_id,
    });
    await expect(api.getConversation(first.conversation_id)).resolves.toMatchObject({
      conversation_id: first.conversation_id,
    });
    await expect(
      api.updateConversation(first.conversation_id, { title: 'Renamed' }),
    ).resolves.toMatchObject({ title: 'Renamed' });
    await expect(api.deleteConversation(first.conversation_id)).resolves.toBeUndefined();
    await expect(
      api.acceptProposal(first.conversation_id, sampleProposal.proposal_id),
    ).resolves.toMatchObject({
      conversation_id: first.conversation_id,
    });
    await expect(
      api.dismissProposal(first.conversation_id, sampleProposal.proposal_id),
    ).resolves.toMatchObject({
      conversation_id: first.conversation_id,
    });
  });
});
