import { describe, expect, it, vi } from 'vitest';
import { ApiProblemError, createApiClient } from './apiClient';

function jsonResponse(body: unknown, status = 200, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json', ...headers },
  });
}

describe('FetchApiClient', () => {
  it('attaches Authorization, traceparent, x-correlation-id, and query params', async () => {
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(jsonResponse({ ok: true }));
    const client = createApiClient({
      baseUrl: 'http://localhost:8080/',
      getAccessToken: () => 'test-token-123',
      fetchImpl: fetchMock,
    });

    const result = await client.get<{ ok: boolean }>('/api/v1/auth/me', {
      query: { active: true, empty: undefined, nullable: null },
    });

    expect(result).toEqual({ ok: true });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const call = fetchMock.mock.calls[0];
    expect(call?.[0]).toBe('http://localhost:8080/api/v1/auth/me?active=true');
    const headers = new Headers(call?.[1]?.headers);
    expect(headers.get('Authorization')).toBe('Bearer test-token-123');
    expect(headers.get('traceparent')).toMatch(/^00-[0-9a-f]{32}-[0-9a-f]{16}-01$/);
    expect(headers.get('x-correlation-id')).toBeTruthy();
  });

  it('omits Authorization when skipAuth is true', async () => {
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValue(jsonResponse({ auth_mode: 'dev_bypass' }));
    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'secret-token',
      fetchImpl: fetchMock,
    });

    await client.get('/api/v1/auth/config', { skipAuth: true });
    const headers = new Headers(fetchMock.mock.calls[0]?.[1]?.headers);
    expect(headers.get('Authorization')).toBeNull();
  });

  it('parses RFC 7807 application/problem+json responses into ApiProblemError', async () => {
    const problem = {
      type: 'urn:switchback:problem:validation-failed',
      title: 'Validation Failed',
      status: 422,
      detail: 'One or more request fields failed validation.',
      instance: '/api/v1/auth/settings',
      correlation_id: 'corr-abc-123',
      errors: [{ field: 'morning_sync_time', code: 'format', message: 'Must be HH:MM' }],
    };
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(JSON.stringify(problem), {
        status: 422,
        headers: {
          'Content-Type': 'application/problem+json',
          'retry-after': '15',
        },
      }),
    );
    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => null,
      fetchImpl: fetchMock,
    });

    await expect(
      client.patch('/api/v1/auth/settings', { morning_sync_time: 'bad' }),
    ).rejects.toMatchObject({
      name: 'ApiProblemError',
      status: 422,
      problemType: 'urn:switchback:problem:validation-failed',
      correlationId: 'corr-abc-123',
      retryAfterSecs: 15,
      errors: [{ field: 'morning_sync_time', code: 'format', message: 'Must be HH:MM' }],
    });
  });

  it('handles non-JSON HTTP errors gracefully', async () => {
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(
      new Response('Bad Gateway', {
        status: 502,
        statusText: 'Bad Gateway',
        headers: { 'x-correlation-id': 'gw-corr-1' },
      }),
    );
    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => null,
      fetchImpl: fetchMock,
    });

    let caught: unknown;
    try {
      await client.get('/api/v1/sync/status');
    } catch (err: unknown) {
      caught = err;
    }
    expect(caught).toBeInstanceOf(ApiProblemError);
    if (caught instanceof ApiProblemError) {
      expect(caught.status).toBe(502);
      expect(caught.correlationId).toBe('gw-corr-1');
    }
  });

  it('handles 204 No Content on DELETE', async () => {
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(new Response(null, { status: 204 }));
    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'tok',
      fetchImpl: fetchMock,
    });

    await expect(client.delete('/api/v1/auth/api-keys/gemini')).resolves.toBeUndefined();
  });

  it('throws timeout ApiProblemError when request exceeds timeoutMs', async () => {
    const fetchMock = vi.fn<typeof fetch>().mockImplementation((_url, init) => {
      return new Promise((_resolve, reject) => {
        init?.signal?.addEventListener('abort', () => {
          reject(new DOMException('Aborted', 'AbortError'));
        });
      });
    });
    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => null,
      fetchImpl: fetchMock,
    });

    await expect(client.get('/api/v1/slow', { timeoutMs: 15 })).rejects.toMatchObject({
      name: 'ApiProblemError',
      status: 504,
      problemType: 'urn:switchback:problem:timeout',
    });
  });

  it('streams parsed SSE frames via openStream', async () => {
    const encoder = new TextEncoder();
    const stream = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(encoder.encode('event: token\ndata: Hello\n\n'));
        controller.enqueue(encoder.encode('event: done\nid: 42\ndata: {"ok":true}\n\n'));
        controller.close();
      },
    });
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(
      new Response(stream, {
        status: 200,
        headers: { 'Content-Type': 'text/event-stream' },
      }),
    );
    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'tok',
      fetchImpl: fetchMock,
    });

    const events = [];
    for await (const ev of client.openStream('/api/v1/coach/conversations/c1/messages', {
      text: 'hi',
    })) {
      events.push(ev);
    }
    expect(events).toEqual([
      { event: 'token', data: 'Hello' },
      { event: 'done', id: '42', data: '{"ok":true}' },
    ]);
  });

  it('retries once with refreshed bearer token when onUnauthorized recovers a 401', async () => {
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(new Response(JSON.stringify({ status: 401 }), { status: 401 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ ok: true }), { status: 200 }));
    const onUnauthorized = vi.fn<() => Promise<string | null>>().mockResolvedValue('fresh-jwt');

    const client = createApiClient({
      baseUrl: '',
      getAccessToken: () => 'expired-jwt',
      onUnauthorized,
      fetchImpl: fetchMock,
    });

    const data = await client.get<{ ok: boolean }>('/api/v1/auth/me');
    expect(data).toEqual({ ok: true });
    expect(onUnauthorized).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(2);
    const retryHeaders = new Headers(fetchMock.mock.calls[1]?.[1]?.headers);
    expect(retryHeaders.get('Authorization')).toBe('Bearer fresh-jwt');
  });

  it('routes openStream to streamBaseUrl while keeping REST requests on baseUrl and recovers 401 on stream open', async () => {
    const encoder = new TextEncoder();
    const sseBody = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(encoder.encode('event: delta\ndata: {"text":"Hi"}\n\n'));
        controller.close();
      },
    });
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(jsonResponse({ ok: true }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ status: 401 }), { status: 401 }))
      .mockResolvedValueOnce(
        new Response(sseBody, {
          status: 200,
          headers: { 'Content-Type': 'text/event-stream' },
        }),
      );
    const onUnauthorized = vi
      .fn<() => Promise<string | null>>()
      .mockResolvedValue('fresh-stream-jwt');

    const client = createApiClient({
      baseUrl: '',
      streamBaseUrl: 'https://switchback-api.example.run.app/',
      getAccessToken: () => 'expired-jwt',
      onUnauthorized,
      fetchImpl: fetchMock,
    });

    await client.get('/api/v1/auth/me');
    expect(fetchMock.mock.calls[0]?.[0]).toBe('/api/v1/auth/me');

    const frames = [];
    for await (const frame of client.openStream('/api/v1/coach/conversations/c1/messages', {
      content: 'hi',
    })) {
      frames.push(frame);
    }

    expect(fetchMock.mock.calls[1]?.[0]).toBe(
      'https://switchback-api.example.run.app/api/v1/coach/conversations/c1/messages',
    );
    expect(fetchMock.mock.calls[2]?.[0]).toBe(
      'https://switchback-api.example.run.app/api/v1/coach/conversations/c1/messages',
    );
    expect(onUnauthorized).toHaveBeenCalledTimes(1);
    const retryHeaders = new Headers(fetchMock.mock.calls[2]?.[1]?.headers);
    expect(retryHeaders.get('Authorization')).toBe('Bearer fresh-stream-jwt');
    expect(frames).toEqual([{ event: 'delta', data: '{"text":"Hi"}' }]);
  });
});
