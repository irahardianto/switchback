import {
  createCoreTrimDiff,
  createPendingTriageProposal,
  createThresholdSwapDiff,
} from '@/features/proposals/api/mockFixtures';
import { YOUTUBE_SEARCH_PREFIX } from '../types';
import type {
  CoachFormCue,
  CoachIntent,
  ConversationDetailResponse,
  ConversationSummary,
  ProposalResponse,
} from '../types';

export function buildSafeYoutubeSearchUrl(query: string): string {
  const encoded = encodeURIComponent(query.trim()).replace(
    /[!'()*]/g,
    (ch) => `%${ch.charCodeAt(0).toString(16).toUpperCase()}`,
  );
  return `${YOUTUBE_SEARCH_PREFIX}${encoded}`;
}

export function createInitialProposal(): ProposalResponse {
  return createPendingTriageProposal({
    title: "Swap today's threshold run for Easy Zone 2",
    rationale:
      'Moving Threshold Intervals to Saturday protects your Primary Half Marathon plan while keeping today aerobic.',
    decisionLayer: 'mock',
    diffs: [createThresholdSwapDiff(), createCoreTrimDiff('diff-2')],
    escalatedConversationId: 'conv-8821',
  });
}

function createTravelConversation(initialProposal: ProposalResponse): ConversationDetailResponse {
  return {
    conversation_id: 'conv-8821',
    title: 'Adjusting threshold week after travel',
    proposal_id: 'prop-001',
    plan_id: 'plan-hm-2027',
    messages: [
      {
        message_id: 'msg-001',
        role: 'user',
        content: 'Why should I skip threshold intervals today?',
        tool_calls: [],
        proposal_cards: [],
        form_cues: [],
        usage: null,
        created_at: '2026-12-31T08:20:05Z',
      },
      {
        message_id: 'msg-002',
        role: 'assistant',
        content:
          'Your overnight **HRV is 47.2 ms** (`-19.2%` vs your 30-day baseline of 58.4 ms) and **ACWR sits at 1.42** after yesterday’s travel.\n\n- Swapping today to **35m Easy Zone 2** preserves aerobic stimulus without digging deeper into fatigue.\n- Moving threshold to **Saturday** lets you hit the full `3x10m` session with higher quality.',
        tool_calls: [
          {
            tool_call_id: 'tc-1',
            name: 'get_readiness_summary',
            status: 'completed',
            summary: 'Score 52 (caution), HRV -19.2%, ACWR 1.42',
          },
          {
            tool_call_id: 'tc-2',
            name: 'lookup_form_cues',
            status: 'completed',
            summary: 'Loaded hip hinge mobility cues',
          },
        ],
        proposal_cards: [initialProposal],
        form_cues: [
          {
            exercise: 'Hip Hinge Mobility Drill',
            cues: [
              'Maintain neutral lumbar spine throughout the hinge',
              'Drive hips smoothly backward without knee collapse',
              'Complete 2 sets x 8 slow reps before lacing up',
            ],
            youtube_search_url: buildSafeYoutubeSearchUrl('hip hinge mobility drill runners'),
          },
        ],
        usage: {
          provider: 'mock',
          model: 'mock-coach-v1',
          decision_layer: 'mock',
          intent: 'explain_adjustment',
          input_tokens: 412,
          output_tokens: 186,
          estimated_cost_usd: 0,
        },
        created_at: '2026-12-31T08:20:08Z',
      },
    ],
    created_at: '2026-12-31T08:20:00Z',
    updated_at: '2026-12-31T08:20:08Z',
  };
}

function createBaseBuildConversation(): ConversationDetailResponse {
  return {
    conversation_id: 'conv-8820',
    title: 'Base build pacing & Zone 2 targets',
    proposal_id: null,
    plan_id: 'plan-hm-2027',
    messages: [
      {
        message_id: 'msg-010',
        role: 'user',
        content: 'What heart rate ceiling should I hold on easy Zone 2 runs?',
        tool_calls: [],
        proposal_cards: [],
        form_cues: [],
        usage: null,
        created_at: '2026-12-29T16:10:00Z',
      },
      {
        message_id: 'msg-011',
        role: 'assistant',
        content:
          'Keep your aerobic runs anchored between **125–145 bpm** (Zone 2). On fatigued mornings, cap effort at `138 bpm` even if pace drifts 10–15 sec/km slower.',
        tool_calls: [
          {
            tool_call_id: 'tc-10',
            name: 'get_readiness_summary',
            status: 'completed',
            summary: 'Zone 2 ceiling 145 bpm · Aerobic base phase',
          },
        ],
        proposal_cards: [],
        form_cues: [],
        usage: {
          provider: 'mock',
          model: 'mock-coach-v1',
          decision_layer: 'mock',
          intent: 'general_qa',
          input_tokens: 245,
          output_tokens: 92,
          estimated_cost_usd: 0,
        },
        created_at: '2026-12-29T16:10:03Z',
      },
    ],
    created_at: '2026-12-29T16:09:50Z',
    updated_at: '2026-12-29T16:10:03Z',
  };
}

export function createInitialConversations(): ConversationDetailResponse[] {
  return [createTravelConversation(createInitialProposal()), createBaseBuildConversation()];
}

function includesAny(text: string, terms: readonly string[]): boolean {
  return terms.some((term) => text.includes(term));
}

export function classifyMockIntent(prompt: string): CoachIntent {
  const lower = prompt.toLowerCase();
  if (includesAny(lower, ['form', 'glute', 'drill', 'cadence'])) return 'form_guidance';
  if (includesAny(lower, ['swap', 'adjust', 'downgrade', 'travel'])) return 'modify_plan';
  if (lower.includes('build') && lower.includes('plan')) return 'create_plan';
  if (includesAny(lower, ['hrv', 'sleep', 'readiness'])) return 'recovery_triage';
  return 'general_qa';
}

export function buildMockReplyText(includeProposal: boolean, includeCue: boolean): string {
  if (includeProposal && includeCue) {
    return 'Your recovery markers show elevated strain (`ACWR 1.42`, sleep `5h 18m`). I drafted an inline swap to **Easy Aerobic Zone 2 (35m)** and added a **Single-Leg Glute Bridge** activation sequence below.';
  }
  if (includeProposal) {
    return 'Given your `52` caution readiness score, shifting intensity keeps your **Half Marathon** build on track without compounding fatigue. Review the proposed before/after session diff below.';
  }
  if (includeCue) {
    return 'Keep your cadence crisp at **174–178 spm** and prime posterior-chain stability before easy mileage with this quick glute activation drill.';
  }
  return 'Based on your **7-day HRV trend (`47.2 ms`, -19.2% vs baseline)** and elevated `1.42` ACWR, prioritize low-strain aerobic work today.\n\n- Keep heart rate under `145 bpm` (Zone 2).\n- Reassess morning HRV before scheduling high-intensity threshold work.';
}

export function createGluteBridgeCue(): CoachFormCue {
  return {
    exercise: 'Single-Leg Glute Bridge',
    cues: [
      'Press through full heel without arching lower back',
      'Hold level pelvis for 2s at top',
      '2 sets x 10 reps per side before easy run',
    ],
    youtube_search_url: buildSafeYoutubeSearchUrl('single leg glute bridge running form'),
  };
}

export function tokenizeReply(text: string): string[] {
  return text.match(/\S+\s*/g) ?? [text];
}

export function waitWithAbort(ms: number, signal?: AbortSignal): Promise<void> {
  if (ms <= 0) {
    return signal?.aborted
      ? Promise.reject(new DOMException('Aborted', 'AbortError'))
      : Promise.resolve();
  }
  return new Promise((resolve, reject) => {
    if (signal?.aborted) {
      reject(new DOMException('Aborted', 'AbortError'));
      return;
    }
    const timer = setTimeout(() => {
      signal?.removeEventListener('abort', onAbort);
      resolve();
    }, ms);
    const onAbort = (): void => {
      clearTimeout(timer);
      reject(new DOMException('Aborted', 'AbortError'));
    };
    signal?.addEventListener('abort', onAbort, { once: true });
  });
}

export function toConversationSummary(conv: ConversationDetailResponse): ConversationSummary {
  const lastMsg = conv.messages.at(-1);
  return {
    conversation_id: conv.conversation_id,
    title: conv.title,
    proposal_id: conv.proposal_id,
    plan_id: conv.plan_id,
    message_count: conv.messages.length,
    last_message_preview: lastMsg ? lastMsg.content.slice(0, 88) : null,
    created_at: conv.created_at,
    updated_at: conv.updated_at,
  };
}
