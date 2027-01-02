import { z } from 'zod';
import { generateCorrelationId, generateTraceparent } from './trace';

const ProblemFieldErrorSchema = z.object({
  field: z.string(),
  code: z.string(),
  message: z.string(),
});

const ProblemDetailsSchema = z.object({
  type: z.string(),
  title: z.string(),
  status: z.number().int(),
  detail: z.string(),
  instance: z.string(),
  correlation_id: z.string(),
  errors: z.array(ProblemFieldErrorSchema).default([]),
});

/** Field-level validation error from an RFC 7807 Problem Details response. */
export type ProblemFieldError = z.infer<typeof ProblemFieldErrorSchema>;

/** RFC 7807 `application/problem+json` response shape matching Switchback backend contracts. */
export type ProblemDetails = z.infer<typeof ProblemDetailsSchema>;

/** Structured error thrown by `ApiClient` for HTTP, timeout, and network failures. */
export class ApiProblemError extends Error {
  readonly status: number;
  readonly problemType: string;
  readonly title: string;
  readonly detail: string;
  readonly instance: string;
  readonly correlationId: string;
  readonly errors: readonly ProblemFieldError[];
  readonly retryAfterSecs: number | undefined;

  constructor(params: {
    status: number;
    problemType: string;
    title: string;
    detail: string;
    instance: string;
    correlationId: string;
    errors?: readonly ProblemFieldError[];
    retryAfterSecs?: number | undefined;
  }) {
    super(params.detail || params.title);
    this.name = 'ApiProblemError';
    this.status = params.status;
    this.problemType = params.problemType;
    this.title = params.title;
    this.detail = params.detail;
    this.instance = params.instance;
    this.correlationId = params.correlationId;
    this.errors = params.errors ?? [];
    this.retryAfterSecs = params.retryAfterSecs;
  }
}

/** Query parameter value map accepted by `ApiClient`. */
export type QueryParams = Readonly<Record<string, string | number | boolean | null | undefined>>;

/** Optional per-request overrides for `ApiClient` calls. */
export interface RequestOptions {
  readonly headers?: Readonly<Record<string, string>>;
  readonly query?: QueryParams;
  readonly signal?: AbortSignal;
  readonly timeoutMs?: number;
  readonly skipAuth?: boolean;
}

/** Parsed Server-Sent Event frame emitted by `ApiClient.openStream`. */
export interface SseEvent {
  readonly event: string;
  readonly data: string;
  readonly id?: string | undefined;
}

/** Abstract HTTP & SSE client contract for testability and adapter isolation. */
export interface ApiClient {
  get<T>(path: string, options?: RequestOptions): Promise<T>;
  post<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  put<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  patch<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T>;
  delete(path: string, options?: RequestOptions): Promise<void>;
  postForm<T>(path: string, formData: FormData, options?: RequestOptions): Promise<T>;
  openStream(path: string, body: unknown, options?: RequestOptions): AsyncGenerator<SseEvent>;
}

/** Configuration for constructing a `FetchApiClient`. */
export interface ApiClientConfig {
  readonly baseUrl: string;
  readonly streamBaseUrl?: string | undefined;
  readonly getAccessToken: () => string | null;
  readonly onUnauthorized?: (() => Promise<string | null>) | undefined;
  readonly defaultTimeoutMs?: number;
  readonly fetchImpl?: typeof fetch;
}

const DEFAULT_TIMEOUT_MS = 45_000;

function buildUrl(baseUrl: string, path: string, query?: QueryParams): string {
  const normalizedPath = path.startsWith('/') ? path : `/${path}`;
  const full = `${baseUrl}${normalizedPath}`;
  if (!query) {
    return full;
  }
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value !== undefined && value !== null) {
      params.set(key, String(value));
    }
  }
  const qs = params.toString();
  return qs ? `${full}?${qs}` : full;
}

function parseRetryAfter(header: string | null): number | undefined {
  if (!header) {
    return undefined;
  }
  const parsed = Number.parseInt(header, 10);
  return Number.isFinite(parsed) && parsed >= 0 ? parsed : undefined;
}

function composeAbortSignal(
  timeoutMs: number,
  callerSignal?: AbortSignal,
): { signal: AbortSignal; cleanup: () => void; timedOut: () => boolean } {
  const controller = new AbortController();
  let isTimeout = false;

  const timer = setTimeout(() => {
    isTimeout = true;
    controller.abort();
  }, timeoutMs);

  const onCallerAbort = (): void => {
    controller.abort();
  };

  if (callerSignal) {
    if (callerSignal.aborted) {
      controller.abort();
    } else {
      callerSignal.addEventListener('abort', onCallerAbort, { once: true });
    }
  }

  return {
    signal: controller.signal,
    timedOut: () => isTimeout,
    cleanup: () => {
      clearTimeout(timer);
      callerSignal?.removeEventListener('abort', onCallerAbort);
    },
  };
}

async function toProblemError(
  response: Response,
  path: string,
  fallbackCorrelationId: string,
): Promise<ApiProblemError> {
  const responseCorrelationId = response.headers.get('x-correlation-id') ?? fallbackCorrelationId;
  const retryAfterSecs = parseRetryAfter(response.headers.get('retry-after'));

  let rawText: string;
  try {
    rawText = await response.text();
  } catch {
    rawText = '';
  }

  if (rawText) {
    try {
      const json: unknown = JSON.parse(rawText);
      const parsed = ProblemDetailsSchema.safeParse(json);
      if (parsed.success) {
        return new ApiProblemError({
          status: parsed.data.status,
          problemType: parsed.data.type,
          title: parsed.data.title,
          detail: parsed.data.detail,
          instance: parsed.data.instance,
          correlationId: parsed.data.correlation_id,
          errors: parsed.data.errors,
          retryAfterSecs,
        });
      }
    } catch {
      // Non-JSON error body falls through to generic problem error below.
    }
  }

  return new ApiProblemError({
    status: response.status,
    problemType: 'urn:switchback:problem:http-error',
    title: response.statusText || 'Request Failed',
    detail: response.statusText || `HTTP ${response.status} while calling ${path}.`,
    instance: path,
    correlationId: responseCorrelationId,
    errors: [],
    retryAfterSecs,
  });
}

interface SseAccumulator {
  event: string;
  id: string | undefined;
  dataLines: string[];
}

interface ExecuteRequestParams {
  readonly method: string;
  readonly path: string;
  readonly body: unknown;
  readonly options: RequestOptions | undefined;
  readonly accept: string;
  readonly baseUrlOverride?: string;
}

function parseSseField(line: string): { field: string; value: string } | null {
  if (!line || line.startsWith(':')) {
    return null;
  }
  const colonIndex = line.indexOf(':');
  if (colonIndex === -1) {
    return { field: line, value: '' };
  }
  const rawValue = line.slice(colonIndex + 1);
  return {
    field: line.slice(0, colonIndex),
    value: rawValue.startsWith(' ') ? rawValue.slice(1) : rawValue,
  };
}

function applySseField(state: SseAccumulator, entry: { field: string; value: string }): void {
  switch (entry.field) {
    case 'event':
      state.event = entry.value;
      return;
    case 'data':
      state.dataLines.push(entry.value);
      return;
    case 'id':
      state.id = entry.value;
      return;
    default:
      return;
  }
}

function parseSseBlock(block: string): SseEvent | null {
  const state: SseAccumulator = { event: 'message', id: undefined, dataLines: [] };
  for (const line of block.split(/\r?\n/)) {
    const entry = parseSseField(line);
    if (entry) {
      applySseField(state, entry);
    }
  }
  if (state.dataLines.length === 0) {
    return null;
  }
  return {
    event: state.event,
    data: state.dataLines.join('\n'),
    ...(state.id !== undefined ? { id: state.id } : {}),
  };
}

function extractSseEvents(parts: readonly string[]): SseEvent[] {
  const events: SseEvent[] = [];
  for (const part of parts) {
    const parsed = parseSseBlock(part);
    if (parsed) {
      events.push(parsed);
    }
  }
  return events;
}

function splitSseBuffer(buffer: string): { parts: string[]; remainder: string } {
  const parts = buffer.split(/\r?\n\r?\n/);
  const remainder = parts.pop() ?? '';
  return { parts, remainder };
}

async function bindStreamAbort(
  reader: ReadableStreamDefaultReader<Uint8Array>,
  callerSignal?: AbortSignal,
): Promise<(() => void) | null> {
  const onCallerAbort = (): void => {
    void reader.cancel();
  };
  if (!callerSignal) {
    return null;
  }
  if (callerSignal.aborted) {
    await reader.cancel();
    throw new DOMException('Aborted', 'AbortError');
  }
  callerSignal.addEventListener('abort', onCallerAbort, { once: true });
  return () => {
    callerSignal.removeEventListener('abort', onCallerAbort);
  };
}

function serializeRequestBody(body: unknown, headers: Headers): BodyInit | undefined {
  if (body === undefined) {
    return undefined;
  }
  const isFormData = typeof FormData !== 'undefined' && body instanceof FormData;
  if (isFormData) {
    return body;
  }
  if (!headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }
  return JSON.stringify(body);
}

function mapFetchError(
  err: unknown,
  path: string,
  correlationId: string,
  isTimeout: boolean,
): Error {
  if (isTimeout) {
    return new ApiProblemError({
      status: 504,
      problemType: 'urn:switchback:problem:timeout',
      title: 'Request Timed Out',
      detail: 'The server did not respond in time. Please try again.',
      instance: path,
      correlationId,
    });
  }
  if (err instanceof DOMException && err.name === 'AbortError') {
    return err;
  }
  const message = err instanceof Error ? err.message : 'Network error while contacting the server.';
  return new ApiProblemError({
    status: 0,
    problemType: 'urn:switchback:problem:network-error',
    title: 'Network Error',
    detail: message,
    instance: path,
    correlationId,
  });
}

async function assertResponseOk(response: Response, path: string): Promise<void> {
  if (!response.ok) {
    throw await toProblemError(
      response,
      path,
      response.headers.get('x-correlation-id') ?? generateCorrelationId(),
    );
  }
}

async function requireStreamBody(
  response: Response,
  path: string,
): Promise<ReadableStream<Uint8Array>> {
  await assertResponseOk(response, path);
  if (!response.body) {
    throw new ApiProblemError({
      status: 502,
      problemType: 'urn:switchback:problem:empty-stream',
      title: 'Stream Unavailable',
      detail: 'Response did not include a readable event stream.',
      instance: path,
      correlationId: response.headers.get('x-correlation-id') ?? generateCorrelationId(),
    });
  }
  return response.body;
}

/** Default `fetch`-based `ApiClient` enforcing W3C tracing and RFC 7807 error parsing. */
export class FetchApiClient implements ApiClient {
  private readonly baseUrl: string;
  private readonly streamBaseUrl: string;
  private readonly getAccessToken: () => string | null;
  private readonly onUnauthorized: (() => Promise<string | null>) | undefined;
  private readonly defaultTimeoutMs: number;
  private readonly fetchImpl: typeof fetch;

  constructor(config: ApiClientConfig) {
    this.baseUrl = config.baseUrl.replace(/\/+$/, '');
    this.streamBaseUrl = (config.streamBaseUrl ?? config.baseUrl).replace(/\/+$/, '');
    this.getAccessToken = config.getAccessToken;
    this.onUnauthorized = config.onUnauthorized;
    this.defaultTimeoutMs = config.defaultTimeoutMs ?? DEFAULT_TIMEOUT_MS;
    this.fetchImpl = config.fetchImpl ?? ((input, init) => fetch(input, init));
  }

  async get<T>(path: string, options?: RequestOptions): Promise<T> {
    return this.requestJson<T>('GET', path, undefined, options);
  }

  async post<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
    return this.requestJson<T>('POST', path, body, options);
  }

  async put<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
    return this.requestJson<T>('PUT', path, body, options);
  }

  async patch<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
    return this.requestJson<T>('PATCH', path, body, options);
  }

  async delete(path: string, options?: RequestOptions): Promise<void> {
    const response = await this.execute({
      method: 'DELETE',
      path,
      body: undefined,
      options,
      accept: 'application/json',
    });
    await assertResponseOk(response, path);
  }

  async postForm<T>(path: string, formData: FormData, options?: RequestOptions): Promise<T> {
    const response = await this.execute({
      method: 'POST',
      path,
      body: formData,
      options,
      accept: 'application/json',
    });
    await assertResponseOk(response, path);
    return (await response.json()) as T;
  }

  async *openStream(
    path: string,
    body: unknown,
    options?: RequestOptions,
  ): AsyncGenerator<SseEvent> {
    const response = await this.execute({
      method: 'POST',
      path,
      body,
      options,
      accept: 'text/event-stream',
      baseUrlOverride: this.streamBaseUrl,
    });
    const streamBody = await requireStreamBody(response, path);
    const reader = streamBody.getReader();
    const decoder = new TextDecoder();
    const callerSignal = options?.signal;
    const detachAbort = await bindStreamAbort(reader, callerSignal);
    let buffer = '';

    try {
      for (;;) {
        const chunk = await reader.read();
        if (callerSignal?.aborted) {
          throw new DOMException('Aborted', 'AbortError');
        }
        if (chunk.done) {
          break;
        }
        buffer += decoder.decode(chunk.value, { stream: true });
        const split = splitSseBuffer(buffer);
        buffer = split.remainder;
        for (const event of extractSseEvents(split.parts)) {
          yield event;
        }
      }
      const trailing = buffer.trim().length > 0 ? parseSseBlock(buffer) : null;
      if (trailing) {
        yield trailing;
      }
    } finally {
      detachAbort?.();
      reader.releaseLock();
    }
  }

  private async requestJson<T>(
    method: string,
    path: string,
    body: unknown,
    options?: RequestOptions,
  ): Promise<T> {
    const response = await this.execute({
      method,
      path,
      body,
      options,
      accept: 'application/json',
    });
    await assertResponseOk(response, path);
    if (response.status === 204) {
      return undefined as T;
    }
    const text = await response.text();
    if (!text) {
      return undefined as T;
    }
    return JSON.parse(text) as T;
  }

  private buildHeaders(accept: string, correlationId: string, options?: RequestOptions): Headers {
    const headers = new Headers(options?.headers);
    headers.set('Accept', accept);
    headers.set('traceparent', generateTraceparent());
    headers.set('x-correlation-id', correlationId);
    if (!options?.skipAuth) {
      const token = this.getAccessToken();
      if (token) {
        headers.set('Authorization', `Bearer ${token}`);
      }
    }
    return headers;
  }

  private async sendWithAuthRetry(
    url: string,
    init: RequestInit,
    headers: Headers,
    skipAuth: boolean,
  ): Promise<Response> {
    const firstResponse = await this.fetchImpl(url, init);
    if (firstResponse.status !== 401 || skipAuth || !this.onUnauthorized) {
      return firstResponse;
    }
    const refreshedToken = await this.onUnauthorized();
    if (!refreshedToken) {
      return firstResponse;
    }
    const retryHeaders = new Headers(headers);
    retryHeaders.set('Authorization', `Bearer ${refreshedToken}`);
    return this.fetchImpl(url, { ...init, headers: retryHeaders });
  }

  private async execute(params: ExecuteRequestParams): Promise<Response> {
    const correlationId = generateCorrelationId();
    const headers = this.buildHeaders(params.accept, correlationId, params.options);
    const serializedBody = serializeRequestBody(params.body, headers);
    const url = buildUrl(
      params.baseUrlOverride ?? this.baseUrl,
      params.path,
      params.options?.query,
    );
    const { signal, cleanup, timedOut } = composeAbortSignal(
      params.options?.timeoutMs ?? this.defaultTimeoutMs,
      params.options?.signal,
    );

    try {
      const init: RequestInit = {
        method: params.method,
        headers,
        signal,
        ...(serializedBody !== undefined ? { body: serializedBody } : {}),
      };
      return await this.sendWithAuthRetry(url, init, headers, Boolean(params.options?.skipAuth));
    } catch (err: unknown) {
      throw mapFetchError(err, params.path, correlationId, timedOut());
    } finally {
      cleanup();
    }
  }
}

/** Creates a typed `FetchApiClient` instance. */
export function createApiClient(config: ApiClientConfig): ApiClient {
  return new FetchApiClient(config);
}
