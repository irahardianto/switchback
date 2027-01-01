import type { SseEvent } from '@/lib/apiClient';
import {
  SseDeltaPayloadSchema,
  SseDonePayloadSchema,
  SseErrorPayloadSchema,
  SseFormCuePayloadSchema,
  SseMetaPayloadSchema,
  SseProposalCardPayloadSchema,
  SseToolCallPayloadSchema,
} from './types';
import type { CoachSseEvent } from './types';

/** Parse failure metadata emitted when an SSE frame contains malformed JSON or invalid schema. */
export interface CoachSseParseError {
  readonly ok: false;
  readonly reason: 'malformed_json' | 'invalid_payload' | 'unknown_event';
  readonly rawEvent: string;
  readonly detail: string;
}

/** Discriminated result of parsing a single SSE frame into a typed `CoachSseEvent`. */
export type CoachSseParseResult =
  { readonly ok: true; readonly event: CoachSseEvent } | CoachSseParseError;

/** Incremental line-oriented SSE frame parser safe across arbitrary chunk boundaries. */
export interface SseFrameParser {
  feed(chunk: string): SseEvent[];
  finish(): SseEvent[];
}

function buildFrame(
  eventName: string,
  id: string | undefined,
  dataLines: readonly string[],
): SseEvent | null {
  if (dataLines.length === 0) {
    return null;
  }
  return {
    event: eventName || 'message',
    data: dataLines.join('\n'),
    ...(id !== undefined ? { id } : {}),
  };
}

/**
 * Creates a stateful incremental SSE frame parser that handles arbitrary chunk splits
 * (including split `\r\n`, multi-line `data:` blocks, comments, and trailing EOF).
 */
export function createSseFrameParser(): SseFrameParser {
  let buffer = '';
  let currentEvent = '';
  let currentId: string | undefined;
  let dataLines: string[] = [];

  function processLine(line: string, out: SseEvent[]): void {
    if (line === '') {
      const frame = buildFrame(currentEvent, currentId, dataLines);
      if (frame) {
        out.push(frame);
      }
      currentEvent = '';
      currentId = undefined;
      dataLines = [];
      return;
    }

    if (line.startsWith(':')) {
      return;
    }

    const colonIndex = line.indexOf(':');
    const field = colonIndex === -1 ? line : line.slice(0, colonIndex);
    const rawValue = colonIndex === -1 ? '' : line.slice(colonIndex + 1);
    const value = rawValue.startsWith(' ') ? rawValue.slice(1) : rawValue;

    if (field === 'event') {
      currentEvent = value;
    } else if (field === 'data') {
      dataLines.push(value);
    } else if (field === 'id' && !value.includes('\0')) {
      currentId = value;
    }
  }

  function drainLines(flush: boolean, out: SseEvent[]): void {
    let start = 0;
    for (let i = 0; i < buffer.length; i += 1) {
      const ch = buffer[i];
      if (ch === '\n') {
        const line = buffer.slice(start, i);
        processLine(line, out);
        start = i + 1;
      } else if (ch === '\r') {
        const next = buffer[i + 1];
        if (next === '\n') {
          const line = buffer.slice(start, i);
          processLine(line, out);
          i += 1;
          start = i + 1;
        } else if (next !== undefined || flush) {
          const line = buffer.slice(start, i);
          processLine(line, out);
          start = i + 1;
        } else {
          // Hold trailing '\r' until the next chunk arrives in case it is '\r\n'.
          break;
        }
      }
    }

    buffer = buffer.slice(start);

    if (flush && buffer.length > 0) {
      processLine(buffer, out);
      buffer = '';
    }
  }

  return {
    feed(chunk: string): SseEvent[] {
      if (chunk.length === 0) {
        return [];
      }
      buffer += chunk;
      const frames: SseEvent[] = [];
      drainLines(false, frames);
      return frames;
    },

    finish(): SseEvent[] {
      const frames: SseEvent[] = [];
      drainLines(true, frames);
      const trailing = buildFrame(currentEvent, currentId, dataLines);
      if (trailing) {
        frames.push(trailing);
      }
      currentEvent = '';
      currentId = undefined;
      dataLines = [];
      return frames;
    },
  };
}

/**
 * Safely parses a single raw `SseEvent` frame into a validated `CoachSseEvent` union.
 * Never throws on malformed JSON or invalid payloads.
 */
export function parseCoachSseEvent(frame: SseEvent): CoachSseParseResult {
  let json: unknown;
  try {
    json = JSON.parse(frame.data);
  } catch (err: unknown) {
    return {
      ok: false,
      reason: 'malformed_json',
      rawEvent: frame.event,
      detail: err instanceof Error ? err.message : 'Invalid JSON in SSE data frame.',
    };
  }

  switch (frame.event) {
    case 'meta': {
      const parsed = SseMetaPayloadSchema.safeParse(json);
      return parsed.success
        ? { ok: true, event: { type: 'meta', data: parsed.data } }
        : { ok: false, reason: 'invalid_payload', rawEvent: 'meta', detail: parsed.error.message };
    }
    case 'delta': {
      const parsed = SseDeltaPayloadSchema.safeParse(json);
      return parsed.success
        ? { ok: true, event: { type: 'delta', data: parsed.data } }
        : { ok: false, reason: 'invalid_payload', rawEvent: 'delta', detail: parsed.error.message };
    }
    case 'tool_call': {
      const parsed = SseToolCallPayloadSchema.safeParse(json);
      return parsed.success
        ? { ok: true, event: { type: 'tool_call', data: parsed.data } }
        : {
            ok: false,
            reason: 'invalid_payload',
            rawEvent: 'tool_call',
            detail: parsed.error.message,
          };
    }
    case 'proposal_card': {
      const parsed = SseProposalCardPayloadSchema.safeParse(json);
      return parsed.success
        ? { ok: true, event: { type: 'proposal_card', data: parsed.data } }
        : {
            ok: false,
            reason: 'invalid_payload',
            rawEvent: 'proposal_card',
            detail: parsed.error.message,
          };
    }
    case 'form_cue': {
      const parsed = SseFormCuePayloadSchema.safeParse(json);
      return parsed.success
        ? { ok: true, event: { type: 'form_cue', data: parsed.data } }
        : {
            ok: false,
            reason: 'invalid_payload',
            rawEvent: 'form_cue',
            detail: parsed.error.message,
          };
    }
    case 'done': {
      const parsed = SseDonePayloadSchema.safeParse(json);
      return parsed.success
        ? { ok: true, event: { type: 'done', data: parsed.data } }
        : { ok: false, reason: 'invalid_payload', rawEvent: 'done', detail: parsed.error.message };
    }
    case 'error': {
      const parsed = SseErrorPayloadSchema.safeParse(json);
      return parsed.success
        ? { ok: true, event: { type: 'error', data: parsed.data } }
        : { ok: false, reason: 'invalid_payload', rawEvent: 'error', detail: parsed.error.message };
    }
    default:
      return {
        ok: false,
        reason: 'unknown_event',
        rawEvent: frame.event,
        detail: `Unrecognized Coach SSE event type "${frame.event}".`,
      };
  }
}

/** Options for streaming parsed `CoachSseEvent` frames from a `ReadableStream`. */
export interface StreamCoachSseOptions {
  readonly onParseError?: (error: CoachSseParseError) => void;
}

/**
 * Decodes a `ReadableStream<Uint8Array>` incrementally into validated `CoachSseEvent` values,
 * preserving multibyte UTF-8 characters across chunk boundaries and releasing the reader lock.
 */
export async function* streamCoachSseEvents(
  body: ReadableStream<Uint8Array>,
  options?: StreamCoachSseOptions,
): AsyncGenerator<CoachSseEvent> {
  const reader = body.getReader();
  const decoder = new TextDecoder('utf-8');
  const parser = createSseFrameParser();

  try {
    for (;;) {
      const chunk = await reader.read();
      if (chunk.done) {
        break;
      }
      const text = decoder.decode(chunk.value, { stream: true });
      const frames = parser.feed(text);
      for (const frame of frames) {
        const result = parseCoachSseEvent(frame);
        if (result.ok) {
          yield result.event;
        } else {
          options?.onParseError?.(result);
        }
      }
    }

    const tail = decoder.decode();
    if (tail.length > 0) {
      for (const frame of parser.feed(tail)) {
        const result = parseCoachSseEvent(frame);
        if (result.ok) {
          yield result.event;
        } else {
          options?.onParseError?.(result);
        }
      }
    }

    for (const frame of parser.finish()) {
      const result = parseCoachSseEvent(frame);
      if (result.ok) {
        yield result.event;
      } else {
        options?.onParseError?.(result);
      }
    }
  } finally {
    reader.releaseLock();
  }
}
