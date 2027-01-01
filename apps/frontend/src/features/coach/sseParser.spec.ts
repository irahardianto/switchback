import { describe, expect, it, vi } from 'vitest';
import { createSseFrameParser, parseCoachSseEvent, streamCoachSseEvents } from './sseParser';
import type { CoachSseEvent } from './types';

function makeChunkedStream(chunks: readonly Uint8Array[]): ReadableStream<Uint8Array> {
  return new ReadableStream<Uint8Array>({
    start(controller) {
      for (const chunk of chunks) {
        controller.enqueue(chunk);
      }
      controller.close();
    },
  });
}

describe('sseParser', () => {
  it('parses frames across arbitrary 1-byte and split-CRLF chunk boundaries including multibyte UTF-8', async () => {
    const ssePayload = [
      ': keepalive comment\r\n\r\n',
      'event: meta\r\n',
      'data: {"conversation_id":"conv-1","user_message_id":"u1","assistant_message_id":"a1","decision_layer":"jev","intent":"explain_adjustment","provider":"gemini","model":"gemini-2.5-flash","correlation_id":"corr-1"}\r\n\r\n',
      'event: delta\r\n',
      'data: {"message_id":"a1",\r\n',
      'data: "text":"HRV −19.2% — steady ⛰️"}\r\n\r\n',
      'event: done\r\n',
      'data: {"conversation_id":"conv-1","assistant_message_id":"a1","finish_reason":"stop","safety_verified":true,"usage":{"provider":"gemini","model":"gemini-2.5-flash","decision_layer":"jev","intent":"explain_adjustment","input_tokens":100,"output_tokens":20,"estimated_cost_usd":0.0001}}',
    ].join('');

    const encoded = new TextEncoder().encode(ssePayload);
    // Split every 3 bytes to guarantee splits inside multibyte UTF-8, inside "\r\n\r\n", and inside JSON.
    const byteChunks: Uint8Array[] = [];
    for (let i = 0; i < encoded.length; i += 3) {
      byteChunks.push(encoded.slice(i, i + 3));
    }

    const events: CoachSseEvent[] = [];
    const onParseError = vi.fn();

    for await (const ev of streamCoachSseEvents(makeChunkedStream(byteChunks), { onParseError })) {
      events.push(ev);
    }

    expect(onParseError).not.toHaveBeenCalled();
    expect(events).toHaveLength(3);
    expect(events[0]?.type).toBe('meta');
    expect(events[1]).toEqual({
      type: 'delta',
      data: { message_id: 'a1', text: 'HRV −19.2% — steady ⛰️' },
    });
    expect(events[2]?.type).toBe('done');
  });

  it('joins multi-line data: fields and handles clean EOF without trailing blank line', () => {
    const parser = createSseFrameParser();
    const first = parser.feed('event: delta\ndata: {"message_id":"a1",\n');
    expect(first).toEqual([]);

    const second = parser.feed('data: "text":"hello"}');
    expect(second).toEqual([]);

    const flushed = parser.finish();
    expect(flushed).toEqual([
      {
        event: 'delta',
        data: '{"message_id":"a1",\n"text":"hello"}',
      },
    ]);
  });

  it('safely reports malformed JSON, invalid payloads, and unknown event names without throwing', async () => {
    const raw = [
      'event: delta\ndata: {not-valid-json\n\n',
      'event: meta\ndata: {"conversation_id":"c1"}\n\n',
      'event: custom_ping\ndata: {"ok":true}\n\n',
      'event: error\ndata: {"code":"upstream_error","message":"Interrupted","correlation_id":"c-99","retryable":true}\n\n',
    ].join('');

    const stream = makeChunkedStream([new TextEncoder().encode(raw)]);
    const events: CoachSseEvent[] = [];
    const parseErrors: string[] = [];

    for await (const ev of streamCoachSseEvents(stream, {
      onParseError: (err) => parseErrors.push(err.reason),
    })) {
      events.push(ev);
    }

    expect(parseErrors).toEqual(['malformed_json', 'invalid_payload', 'unknown_event']);
    expect(events).toEqual([
      {
        type: 'error',
        data: {
          code: 'upstream_error',
          message: 'Interrupted',
          correlation_id: 'c-99',
          retryable: true,
        },
      },
    ]);
  });

  it('validates tool_call, proposal_card, and form_cue SSE frames', () => {
    const toolResult = parseCoachSseEvent({
      event: 'tool_call',
      data: JSON.stringify({
        tool_call_id: 'tc-1',
        name: 'get_readiness_summary',
        status: 'completed',
        summary: 'Score 52',
      }),
    });
    expect(toolResult.ok).toBe(true);

    const cueResult = parseCoachSseEvent({
      event: 'form_cue',
      data: JSON.stringify({
        message_id: 'm1',
        exercise: 'Single-Leg Glute Bridge',
        cues: ['Level pelvis'],
        youtube_search_url: 'https://www.youtube.com/results?search_query=glute%20bridge',
      }),
    });
    expect(cueResult.ok).toBe(true);

    const proposalResult = parseCoachSseEvent({
      event: 'proposal_card',
      data: JSON.stringify({
        message_id: 'm1',
        proposal: {
          proposal_id: 'prop-sse-1',
          status: 'pending',
          trigger: 'coach',
          severity: 'caution',
          title: 'Swap today to Easy Z2',
          situational_brief: 'HRV dipped below baseline.',
          rationale: 'Protects primary plan.',
          recommended_action: 'downgrade_today',
          decision_layer: 'mock',
          risk_scores: {
            overtraining_risk: 0.65,
            missed_key_session: 0.15,
            schedule_conflict: 0.3,
            confidence: 0.82,
          },
          affected_plan_ids: ['plan-1'],
          diffs: [
            {
              diff_id: 'diff-1',
              operation: 'modify_session',
              plan_id: 'plan-1',
              plan_priority: 'primary',
              session_id: 'sess-1',
              before: null,
              after: {
                date: null,
                title: 'Easy Aerobic Zone 2',
                intensity: null,
                planned_duration_min: 35,
                planned_load: null,
                description: null,
              },
            },
          ],
          escalated_conversation_id: null,
          decision_note: null,
          decided_at: null,
          expires_at: '2027-01-01T10:59:59Z',
          created_at: '2026-12-31T08:10:03Z',
          updated_at: '2026-12-31T08:10:03Z',
        },
      }),
    });
    expect(proposalResult.ok).toBe(true);
    if (proposalResult.ok && proposalResult.event.type === 'proposal_card') {
      expect(proposalResult.event.data.proposal.diffs[0]?.after?.date).toBeNull();
      expect(proposalResult.event.data.proposal.diffs[0]?.after?.planned_load).toBeNull();
    }
  });
});
