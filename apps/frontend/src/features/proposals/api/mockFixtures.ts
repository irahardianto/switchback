import type {
  DecisionLayer,
  ProposalDiff,
  ProposalPlanPriority,
  ProposalResponse,
  ProposalSessionSnapshot,
  ProposalTrigger,
} from '../types';

/** Compact specification for a single before/after mock proposal diff entry. */
export interface MockDiffSpec {
  readonly id: string;
  readonly op: ProposalDiff['operation'];
  readonly planId: string;
  readonly priority: ProposalPlanPriority;
  readonly sessionId: string;
  readonly before: ProposalSessionSnapshot;
  readonly after: ProposalSessionSnapshot;
}

/** Customizations for the shared seeded pending triage proposal (`prop-001`). */
export interface PendingTriageProposalOptions {
  readonly proposalId?: string;
  readonly trigger?: ProposalTrigger;
  readonly title?: string;
  readonly rationale?: string;
  readonly decisionLayer?: DecisionLayer;
  readonly affectedPlanIds?: string[];
  readonly diffs?: ProposalDiff[];
  readonly escalatedConversationId?: string | null;
  readonly createdAt?: string;
  readonly updatedAt?: string;
}

export const DEFAULT_TRIAGE_BRIEF =
  'Overnight HRV dropped -19.2% below your 30-day baseline (47.2 vs 58.4 ms), sleep was 5.3h (4.6h 7-day debt), and ACWR reached 1.42 after yesterday’s red-eye flight.';

/** Builds a typed `ProposalDiff` from compact mock fixture fields. */
export function makeProposalDiff(spec: MockDiffSpec): ProposalDiff {
  return {
    diff_id: spec.id,
    operation: spec.op,
    plan_id: spec.planId,
    plan_priority: spec.priority,
    session_id: spec.sessionId,
    before: spec.before,
    after: spec.after,
  };
}

/** Builds a compact session snapshot for mock proposal diffs. */
export function makeSessionSnapshot(
  date: string,
  title: string,
  intensity: NonNullable<ProposalSessionSnapshot['intensity']>,
  plannedDurationMin: number,
  plannedLoad: number,
): ProposalSessionSnapshot {
  return {
    date,
    title,
    intensity,
    planned_duration_min: plannedDurationMin,
    planned_load: plannedLoad,
  };
}

/** Builds the primary threshold-to-Z2 swap diff shared across mock triage views. */
export function createThresholdSwapDiff(): ProposalDiff {
  return makeProposalDiff({
    id: 'diff-1',
    op: 'modify_session',
    planId: 'plan-hm-2027',
    priority: 'primary',
    sessionId: 'sess-045',
    before: makeSessionSnapshot('2026-12-31', 'Threshold Intervals 3x10m', 'threshold', 55, 62.0),
    after: makeSessionSnapshot('2026-12-31', 'Easy Aerobic Zone 2', 'easy', 35, 26.0),
  });
}

/** Builds the threshold move-to-Saturday diff shared by proposals and dashboard mocks. */
export function createThresholdMoveDiff(): ProposalDiff {
  return makeProposalDiff({
    id: 'diff-2',
    op: 'move_session',
    planId: 'plan-hm-2027',
    priority: 'primary',
    sessionId: 'sess-047',
    before: makeSessionSnapshot('2027-01-01', 'Easy Shakeout 40m', 'easy', 40, 28.0),
    after: makeSessionSnapshot('2027-01-02', 'Threshold Intervals 3x10m', 'threshold', 55, 62.0),
  });
}

/** Builds the supporting strength-trim diff used in proposals and coach mocks. */
export function createCoreTrimDiff(diffId = 'diff-3'): ProposalDiff {
  return makeProposalDiff({
    id: diffId,
    op: 'scale_load',
    planId: 'plan-z2-strength',
    priority: 'supporting',
    sessionId: 'sess-203',
    before: makeSessionSnapshot('2026-12-31', 'Core & Posterior Durability', 'strength', 45, 22.0),
    after: makeSessionSnapshot(
      '2026-12-31',
      'Mobility & Hip Activation Trim',
      'recovery',
      25,
      12.0,
    ),
  });
}

/**
 * Creates the canonical pending overtraining triage proposal (`prop-001`) shared by
 * proposals, dashboard, and coach mock adapters to eliminate fixture duplication.
 */
export function createPendingTriageProposal(
  options: PendingTriageProposalOptions = {},
): ProposalResponse {
  const defaultDiffs = [createThresholdSwapDiff(), createThresholdMoveDiff(), createCoreTrimDiff()];
  return {
    proposal_id: options.proposalId ?? 'prop-001',
    status: 'pending',
    trigger: options.trigger ?? 'sync',
    severity: 'caution',
    title: options.title ?? 'Swap today’s threshold intervals for Easy Zone 2 recovery',
    situational_brief: DEFAULT_TRIAGE_BRIEF,
    rationale:
      options.rationale ??
      'Moving Threshold Intervals to Saturday protects your Primary Sub-1:45 Half Marathon quality block while trimming Supporting Core & Strength volume by 45% today.',
    recommended_action: 'downgrade_today',
    decision_layer: options.decisionLayer ?? 'jev',
    risk_scores: {
      overtraining_risk: 0.78,
      missed_key_session: 0.12,
      schedule_conflict: 0.22,
      confidence: 0.86,
    },
    affected_plan_ids: options.affectedPlanIds ?? ['plan-hm-2027', 'plan-z2-strength'],
    diffs: options.diffs ?? defaultDiffs,
    escalated_conversation_id: options.escalatedConversationId ?? null,
    decision_note: null,
    decided_at: null,
    expires_at: '2027-01-01T10:59:59Z',
    created_at: options.createdAt ?? '2026-12-31T08:10:03Z',
    updated_at: options.updatedAt ?? '2026-12-31T08:10:03Z',
  };
}

interface HistoricalProposalSpec {
  readonly id: string;
  readonly status: 'accepted' | 'dismissed';
  readonly trigger: ProposalTrigger;
  readonly severity: ProposalResponse['severity'];
  readonly recommendedAction: ProposalResponse['recommended_action'];
  readonly decisionLayer: DecisionLayer;
  readonly affectedPlanIds: string[];
  readonly riskScores: ProposalResponse['risk_scores'];
  readonly diff: MockDiffSpec;
  readonly copy: {
    readonly title: string;
    readonly brief: string;
    readonly rationale: string;
    readonly decisionNote: string;
  };
  readonly dates: {
    readonly createdAt: string;
    readonly decidedAt: string;
    readonly expiresAt: string;
  };
}

function makeHistoricalProposal(spec: HistoricalProposalSpec): ProposalResponse {
  return {
    proposal_id: spec.id,
    status: spec.status,
    trigger: spec.trigger,
    severity: spec.severity,
    title: spec.copy.title,
    situational_brief: spec.copy.brief,
    rationale: spec.copy.rationale,
    recommended_action: spec.recommendedAction,
    decision_layer: spec.decisionLayer,
    risk_scores: spec.riskScores,
    affected_plan_ids: spec.affectedPlanIds,
    diffs: [makeProposalDiff(spec.diff)],
    escalated_conversation_id: null,
    decision_note: spec.copy.decisionNote,
    decided_at: spec.dates.decidedAt,
    expires_at: spec.dates.expiresAt,
    created_at: spec.dates.createdAt,
    updated_at: spec.dates.decidedAt,
  };
}

const ACCEPTED_COPY = {
  title: 'Trim mid-week strength load ahead of mountain tempo run',
  brief: 'Logged late-night work deadline (5.8h sleep, HRV -9.1% vs 30d) while ACWR stood at 1.24.',
  rationale:
    'Reducing Supporting strength volume by 15m preserves Thursday tempo freshness without touching the Primary Half Marathon schedule.',
  decisionNote: 'Legs felt heavy; mobility trim worked well.',
} as const;

const DISMISSED_COPY = {
  title: 'Convert Sunday progression long run to flat aerobic endurance',
  brief: 'Resting HR ticked up +3 bpm (53 vs 50 bpm) after consecutive hilly runs; ACWR was 1.28.',
  rationale:
    'Removing the final 20m half-marathon pace finish lowers peak neuromuscular strain before Monday travel.',
  decisionNote: 'Felt strong during warmup; kept progression finish.',
} as const;

const ACCEPTED_DIFF: MockDiffSpec = {
  id: 'diff-000-1',
  op: 'scale_load',
  planId: 'plan-z2-strength',
  priority: 'supporting',
  sessionId: 'sess-189',
  before: makeSessionSnapshot('2026-12-25', 'Lower Body Strength 45m', 'strength', 45, 28.0),
  after: makeSessionSnapshot('2026-12-25', 'Posterior Activation 30m', 'recovery', 30, 16.0),
};

const DISMISSED_DIFF: MockDiffSpec = {
  id: 'diff-002-1',
  op: 'modify_session',
  planId: 'plan-hm-2027',
  priority: 'primary',
  sessionId: 'sess-175',
  before: makeSessionSnapshot('2026-12-20', 'Progressive Long Run 90m', 'moderate', 90, 94.0),
  after: makeSessionSnapshot('2026-12-20', 'Flat Aerobic Long Run 85m', 'easy', 85, 76.0),
};

function makeRiskScores(
  overtrainingRisk: number,
  missedKeySession: number,
  scheduleConflict: number,
  confidence: number,
): ProposalResponse['risk_scores'] {
  return {
    overtraining_risk: overtrainingRisk,
    missed_key_session: missedKeySession,
    schedule_conflict: scheduleConflict,
    confidence,
  };
}

/** Seeds the full proposal inbox fixture (pending, accepted, dismissed). */
export function createInitialProposals(): ProposalResponse[] {
  const acceptedDates = {
    createdAt: '2026-12-25T06:15:00Z',
    decidedAt: '2026-12-25T07:42:00Z',
    expiresAt: '2026-12-26T10:59:59Z',
  };
  const dismissedDates = {
    createdAt: '2026-12-20T05:10:00Z',
    decidedAt: '2026-12-20T06:50:00Z',
    expiresAt: '2026-12-21T10:59:59Z',
  };

  return [
    createPendingTriageProposal(),
    makeHistoricalProposal({
      id: 'prop-000',
      status: 'accepted',
      trigger: 'life_event',
      severity: 'info',
      recommendedAction: 'downgrade_today',
      decisionLayer: 'jev',
      affectedPlanIds: ['plan-z2-strength'],
      riskScores: makeRiskScores(0.42, 0.08, 0.35, 0.89),
      diff: ACCEPTED_DIFF,
      copy: ACCEPTED_COPY,
      dates: acceptedDates,
    }),
    makeHistoricalProposal({
      id: 'prop-002',
      status: 'dismissed',
      trigger: 'sync',
      severity: 'caution',
      recommendedAction: 'keep_plan',
      decisionLayer: 'deterministic',
      affectedPlanIds: ['plan-hm-2027'],
      riskScores: makeRiskScores(0.34, 0.25, 0.14, 0.74),
      diff: DISMISSED_DIFF,
      copy: DISMISSED_COPY,
      dates: dismissedDates,
    }),
  ];
}
