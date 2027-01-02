import type { z } from 'zod';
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

class IncrementalSseFrameParser implements SseFrameParser {
  private buffer = '';
  private currentEvent = '';
  private currentId: string | undefined;
  private dataLines: string[] = [];

  private flushCurrent(out: SseEvent[]): void {
    const frame = buildFrame(this.currentEvent, this.currentId, this.dataLines);
    if (frame) {
      out.push(frame);
    }
    this.currentEvent = '';
    this.currentId = undefined;
    this.dataLines = [];
  }

  private processField(line: string): void {
    const colonIndex = line.indexOf(':');
    const field = colonIndex === -1 ? line : line.slice(0, colonIndex);
    const rawValue = colonIndex === -1 ? '' : line.slice(colonIndex + 1);
    const value = rawValue.startsWith(' ') ? rawValue.slice(1) : rawValue;

    if (field === 'event') {
      this.currentEvent = value;
    } else if (field === 'data') {
      this.dataLines.push(value);
    } else if (field === 'id' && !value.includes('\0')) {
      this.currentId = value;
    }
  }

  private processLine(line: string, out: SseEvent[]): void {
    if (line === '') {
      this.flushCurrent(out);
      return;
    }
    if (!line.startsWith(':')) {
      this.processField(line);
    }
  }

  private consumeLineBreak(
    index: number,
    start: number,
    flush: boolean,
    out: SseEvent[],
  ): number | null {
    const ch = this.buffer[index];
    if (ch === '\n') {
      this.processLine(this.buffer.slice(start, index), out);
      return index + 1;
    }
    if (ch !== '\r') return null;

    const next = this.buffer[index + 1];
    if (next === '\n') {
      this.processLine(this.buffer.slice(start, index), out);
      return index + 2;
    }
    if (next !== undefined || flush) {
      this.processLine(this.buffer.slice(start, index), out);
      return index + 1;
    }
    return -1;
  }

  private drainLines(flush: boolean, out: SseEvent[]): void {
    let start = 0;
    let i = 0;
    while (i < this.buffer.length) {
      const nextPos = this.consumeLineBreak(i, start, flush, out);
      if (nextPos === -1) break;
      if (nextPos !== null) {
        start = nextPos;
        i = nextPos;
      } else {
        i += 1;
      }
    }
    this.buffer = this.buffer.slice(start);
    if (flush && this.buffer.length > 0) {
      this.processLine(this.buffer, out);
      this.buffer = '';
    }
  }

  feed(chunk: string): SseEvent[] {
    if (chunk.length === 0) return [];
    this.buffer += chunk;
    const frames: SseEvent[] = [];
    this.drainLines(false, frames);
    return frames;
  }

  finish(): SseEvent[] {
    const frames: SseEvent[] = [];
    this.drainLines(true, frames);
    this.flushCurrent(frames);
    return frames;
  }
}

/**
 * Creates a stateful incremental SSE frame parser that handles arbitrary chunk splits
 * (including split `\r\n`, multi-line `data:` blocks, comments, and trailing EOF).
 */
export function createSseFrameParser(): SseFrameParser {
  return new IncrementalSseFrameParser();
}

type SseEventParser = (json: unknown) => CoachSseParseResult;

function makeEventParser<TEvent extends CoachSseEvent>(
  type: TEvent['type'],
  schema: z.ZodType<TEvent['data']>,
): SseEventParser {
  return (json: unknown): CoachSseParseResult => {
    const parsed = schema.safeParse(json);
    if (!parsed.success) {
      return {
        ok: false,
        reason: 'invalid_payload',
        rawEvent: type,
        detail: parsed.error.message,
      };
    }
    return {
      ok: true,
      event: { type, data: parsed.data } as CoachSseEvent,
    };
  };
}

const SSE_EVENT_PARSERS: ReadonlyMap<string, SseEventParser> = new Map<string, SseEventParser>([
  ['meta', makeEventParser('meta', SseMetaPayloadSchema)],
  ['delta', makeEventParser('delta', SseDeltaPayloadSchema)],
  ['tool_call', makeEventParser('tool_call', SseToolCallPayloadSchema)],
  ['proposal_card', makeEventParser('proposal_card', SseProposalCardPayloadSchema)],
  ['form_cue', makeEventParser('form_cue', SseFormCuePayloadSchema)],
  ['done', makeEventParser('done', SseDonePayloadSchema)],
  ['error', makeEventParser('error', SseErrorPayloadSchema)],
]);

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

  const parser = SSE_EVENT_PARSERS.get(frame.event);
  if (!parser) {
    return {
      ok: false,
      reason: 'unknown_event',
      rawEvent: frame.event,
      detail: `Unrecognized Coach SSE event type "${frame.event}".`,
    };
  }
  return parser(json);
}

/** Options for streaming parsed `CoachSseEvent` frames from a `ReadableStream`. */
export interface StreamCoachSseOptions {
  readonly onParseError?: (error: CoachSseParseError) => void;
}

function* emitParsedFrames(
  frames: readonly SseEvent[],
  onParseError?: (error: CoachSseParseError) => void,
): Generator<CoachSseEvent> {
  for (const frame of frames) {
    const result = parseCoachSseEvent(frame);
    if (result.ok) {
      yield result.event;
    } else {
      onParseError?.(result);
    }
  }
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
  const onParseError = options?.onParseError;

  try {
    for (;;) {
      const chunk = await reader.read();
      if (chunk.done) break;
      const text = decoder.decode(chunk.value, { stream: true });
      yield* emitParsedFrames(parser.feed(text), onParseError);
    }
    const tail = decoder.decode();
    if (tail.length > 0) {
      yield* emitParsedFrames(parser.feed(tail), onParseError);
    }
    yield* emitParsedFrames(parser.finish(), onParseError);
  } finally {
    reader.releaseLock();
  }
}
