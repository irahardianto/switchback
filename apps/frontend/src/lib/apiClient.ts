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

function parseSseBlock(block: string): SseEvent | null {
  const lines = block.split(/\r?\n/);
  let event = 'message';
  let id: string | undefined;
  const dataLines: string[] = [];

  for (const line of lines) {
    if (!line || line.startsWith(':')) {
      continue;
    }
    const colonIndex = line.indexOf(':');
    const field = colonIndex === -1 ? line : line.slice(0, colonIndex);
    const rawValue = colonIndex === -1 ? '' : line.slice(colonIndex + 1);
    const value = rawValue.startsWith(' ') ? rawValue.slice(1) : rawValue;

    if (field === 'event') {
      event = value;
    } else if (field === 'data') {
      dataLines.push(value);
    } else if (field === 'id') {
      id = value;
    }
  }

  if (dataLines.length === 0) {
    return null;
  }

  return {
    event,
    data: dataLines.join('\n'),
    ...(id !== undefined ? { id } : {}),
  };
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
    const response = await this.execute('DELETE', path, undefined, options, 'application/json');
    if (!response.ok) {
      throw await toProblemError(
        response,
        path,
        response.headers.get('x-correlation-id') ?? generateCorrelationId(),
      );
    }
  }

  async postForm<T>(path: string, formData: FormData, options?: RequestOptions): Promise<T> {
    const response = await this.execute('POST', path, formData, options, 'application/json');
    if (!response.ok) {
      throw await toProblemError(
        response,
        path,
        response.headers.get('x-correlation-id') ?? generateCorrelationId(),
      );
    }
    return (await response.json()) as T;
  }

  async *openStream(
    path: string,
    body: unknown,
    options?: RequestOptions,
  ): AsyncGenerator<SseEvent> {
    const response = await this.execute(
      'POST',
      path,
      body,
      options,
      'text/event-stream',
      this.streamBaseUrl,
    );
    if (!response.ok) {
      throw await toProblemError(
        response,
        path,
        response.headers.get('x-correlation-id') ?? generateCorrelationId(),
      );
    }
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

    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    const callerSignal = options?.signal;
    const onCallerAbort = (): void => {
      void reader.cancel();
    };
    if (callerSignal) {
      if (callerSignal.aborted) {
        await reader.cancel();
        throw new DOMException('Aborted', 'AbortError');
      }
      callerSignal.addEventListener('abort', onCallerAbort, { once: true });
    }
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
        const parts = buffer.split(/\r?\n\r?\n/);
        buffer = parts.pop() ?? '';
        for (const part of parts) {
          const parsed = parseSseBlock(part);
          if (parsed) {
            yield parsed;
          }
        }
      }
      if (buffer.trim().length > 0) {
        const trailing = parseSseBlock(buffer);
        if (trailing) {
          yield trailing;
        }
      }
    } finally {
      callerSignal?.removeEventListener('abort', onCallerAbort);
      reader.releaseLock();
    }
  }

  private async requestJson<T>(
    method: string,
    path: string,
    body: unknown,
    options?: RequestOptions,
  ): Promise<T> {
    const response = await this.execute(method, path, body, options, 'application/json');
    if (!response.ok) {
      throw await toProblemError(
        response,
        path,
        response.headers.get('x-correlation-id') ?? generateCorrelationId(),
      );
    }
    if (response.status === 204) {
      return undefined as T;
    }
    const text = await response.text();
    if (!text) {
      return undefined as T;
    }
    return JSON.parse(text) as T;
  }

  private async execute(
    method: string,
    path: string,
    body: unknown,
    options: RequestOptions | undefined,
    accept: string,
    baseUrlOverride?: string,
  ): Promise<Response> {
    const correlationId = generateCorrelationId();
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

    const isFormData = typeof FormData !== 'undefined' && body instanceof FormData;
    const serializedBody =
      body === undefined ? undefined : isFormData ? body : JSON.stringify(body);
    if (body !== undefined && !isFormData && !headers.has('Content-Type')) {
      headers.set('Content-Type', 'application/json');
    }

    const url = buildUrl(baseUrlOverride ?? this.baseUrl, path, options?.query);
    const { signal, cleanup, timedOut } = composeAbortSignal(
      options?.timeoutMs ?? this.defaultTimeoutMs,
      options?.signal,
    );

    try {
      const init: RequestInit = {
        method,
        headers,
        signal,
        ...(serializedBody !== undefined ? { body: serializedBody } : {}),
      };
      const firstResponse = await this.fetchImpl(url, init);
      if (firstResponse.status === 401 && !options?.skipAuth && this.onUnauthorized) {
        const refreshedToken = await this.onUnauthorized();
        if (refreshedToken) {
          const retryHeaders = new Headers(headers);
          retryHeaders.set('Authorization', `Bearer ${refreshedToken}`);
          return await this.fetchImpl(url, {
            ...init,
            headers: retryHeaders,
          });
        }
      }
      return firstResponse;
    } catch (err: unknown) {
      if (timedOut()) {
        throw new ApiProblemError({
          status: 504,
          problemType: 'urn:switchback:problem:timeout',
          title: 'Request Timed Out',
          detail: 'The server did not respond in time. Please try again.',
          instance: path,
          correlationId,
        });
      }
      if (err instanceof DOMException && err.name === 'AbortError') {
        throw err;
      }
      const message =
        err instanceof Error ? err.message : 'Network error while contacting the server.';
      throw new ApiProblemError({
        status: 0,
        problemType: 'urn:switchback:problem:network-error',
        title: 'Network Error',
        detail: message,
        instance: path,
        correlationId,
      });
    } finally {
      cleanup();
    }
  }
}

/** Creates a typed `FetchApiClient` instance. */
export function createApiClient(config: ApiClientConfig): ApiClient {
  return new FetchApiClient(config);
}
