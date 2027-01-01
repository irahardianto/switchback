import { ApiProblemError } from '@/lib/apiClient';
import {
  AcceptProposalRequestSchema,
  DismissProposalRequestSchema,
  EscalateProposalRequestSchema,
} from '../types';
import type {
  AcceptProposalRequest,
  AcceptProposalResponse,
  DismissProposalRequest,
  EscalateProposalRequest,
  EscalateProposalResponse,
  ListProposalsQuery,
  ProposalListResponse,
  ProposalResponse,
} from '../types';
import type { ProposalsApi } from './index';

function createInitialProposals(): ProposalResponse[] {
  return [
    {
      proposal_id: 'prop-001',
      status: 'pending',
      trigger: 'sync',
      severity: 'caution',
      title: 'Swap today’s threshold intervals for Easy Zone 2 recovery',
      situational_brief:
        'Overnight HRV dropped -19.2% below your 30-day baseline (47.2 vs 58.4 ms), sleep was 5.3h (4.6h 7-day debt), and ACWR reached 1.42 after yesterday’s red-eye flight.',
      rationale:
        'Moving Threshold Intervals to Saturday protects your Primary Sub-1:45 Half Marathon quality block while trimming Supporting Core & Strength volume by 45% today.',
      recommended_action: 'downgrade_today',
      decision_layer: 'jev',
      risk_scores: {
        overtraining_risk: 0.78,
        missed_key_session: 0.12,
        schedule_conflict: 0.22,
        confidence: 0.86,
      },
      affected_plan_ids: ['plan-hm-2027', 'plan-z2-strength'],
      diffs: [
        {
          diff_id: 'diff-1',
          operation: 'modify_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: 'sess-045',
          before: {
            date: '2026-12-31',
            title: 'Threshold Intervals 3x10m',
            intensity: 'threshold',
            planned_duration_min: 55,
            planned_load: 62.0,
          },
          after: {
            date: '2026-12-31',
            title: 'Easy Aerobic Zone 2',
            intensity: 'easy',
            planned_duration_min: 35,
            planned_load: 26.0,
          },
        },
        {
          diff_id: 'diff-2',
          operation: 'move_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: 'sess-047',
          before: {
            date: '2027-01-01',
            title: 'Easy Shakeout 40m',
            intensity: 'easy',
            planned_duration_min: 40,
            planned_load: 28.0,
          },
          after: {
            date: '2027-01-02',
            title: 'Threshold Intervals 3x10m',
            intensity: 'threshold',
            planned_duration_min: 55,
            planned_load: 62.0,
          },
        },
        {
          diff_id: 'diff-3',
          operation: 'scale_load',
          plan_id: 'plan-z2-strength',
          plan_priority: 'supporting',
          session_id: 'sess-203',
          before: {
            date: '2026-12-31',
            title: 'Core & Posterior Durability',
            intensity: 'strength',
            planned_duration_min: 45,
            planned_load: 22.0,
          },
          after: {
            date: '2026-12-31',
            title: 'Mobility & Hip Activation Trim',
            intensity: 'recovery',
            planned_duration_min: 25,
            planned_load: 12.0,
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
    {
      proposal_id: 'prop-000',
      status: 'accepted',
      trigger: 'life_event',
      severity: 'info',
      title: 'Trim mid-week strength load ahead of mountain tempo run',
      situational_brief:
        'Logged late-night work deadline (5.8h sleep, HRV -9.1% vs 30d) while ACWR stood at 1.24.',
      rationale:
        'Reducing Supporting strength volume by 15m preserves Thursday tempo freshness without touching the Primary Half Marathon schedule.',
      recommended_action: 'downgrade_today',
      decision_layer: 'jev',
      risk_scores: {
        overtraining_risk: 0.42,
        missed_key_session: 0.08,
        schedule_conflict: 0.35,
        confidence: 0.89,
      },
      affected_plan_ids: ['plan-z2-strength'],
      diffs: [
        {
          diff_id: 'diff-000-1',
          operation: 'scale_load',
          plan_id: 'plan-z2-strength',
          plan_priority: 'supporting',
          session_id: 'sess-189',
          before: {
            date: '2026-12-25',
            title: 'Lower Body Strength 45m',
            intensity: 'strength',
            planned_duration_min: 45,
            planned_load: 28.0,
          },
          after: {
            date: '2026-12-25',
            title: 'Posterior Activation 30m',
            intensity: 'recovery',
            planned_duration_min: 30,
            planned_load: 16.0,
          },
        },
      ],
      escalated_conversation_id: null,
      decision_note: 'Legs felt heavy; mobility trim worked well.',
      decided_at: '2026-12-25T07:42:00Z',
      expires_at: '2026-12-26T10:59:59Z',
      created_at: '2026-12-25T06:15:00Z',
      updated_at: '2026-12-25T07:42:00Z',
    },
    {
      proposal_id: 'prop-002',
      status: 'dismissed',
      trigger: 'sync',
      severity: 'caution',
      title: 'Convert Sunday progression long run to flat aerobic endurance',
      situational_brief:
        'Resting HR ticked up +3 bpm (53 vs 50 bpm) after consecutive hilly runs; ACWR was 1.28.',
      rationale:
        'Removing the final 20m half-marathon pace finish lowers peak neuromuscular strain before Monday travel.',
      recommended_action: 'keep_plan',
      decision_layer: 'deterministic',
      risk_scores: {
        overtraining_risk: 0.34,
        missed_key_session: 0.25,
        schedule_conflict: 0.14,
        confidence: 0.74,
      },
      affected_plan_ids: ['plan-hm-2027'],
      diffs: [
        {
          diff_id: 'diff-002-1',
          operation: 'modify_session',
          plan_id: 'plan-hm-2027',
          plan_priority: 'primary',
          session_id: 'sess-175',
          before: {
            date: '2026-12-20',
            title: 'Progressive Long Run 90m',
            intensity: 'moderate',
            planned_duration_min: 90,
            planned_load: 94.0,
          },
          after: {
            date: '2026-12-20',
            title: 'Flat Aerobic Long Run 85m',
            intensity: 'easy',
            planned_duration_min: 85,
            planned_load: 76.0,
          },
        },
      ],
      escalated_conversation_id: null,
      decision_note: 'Felt strong during warmup; kept progression finish.',
      decided_at: '2026-12-20T06:50:00Z',
      expires_at: '2026-12-21T10:59:59Z',
      created_at: '2026-12-20T05:10:00Z',
      updated_at: '2026-12-20T06:50:00Z',
    },
  ];
}

function cloneProposal(p: ProposalResponse): ProposalResponse {
  return structuredClone(p);
}

function notFound(path: string, message: string): ApiProblemError {
  return new ApiProblemError({
    status: 404,
    problemType: 'urn:switchback:problem:not-found',
    title: 'Not Found',
    detail: message,
    instance: path,
    correlationId: 'mock-proposal-404',
  });
}

function conflict(path: string, message: string): ApiProblemError {
  return new ApiProblemError({
    status: 409,
    problemType: 'urn:switchback:problem:conflict',
    title: 'Conflict',
    detail: message,
    instance: path,
    correlationId: 'mock-proposal-409',
  });
}

/**
 * Creates a deterministic seeded `ProposalsApi` double for `VITE_API_MODE=mock` and Vitest tests.
 * Includes the realistic overtraining triage scenario (HRV -19.2%, 5.3h sleep, ACWR 1.42).
 */
export function createMockProposalsApi(): ProposalsApi {
  let proposals = createInitialProposals();
  let convSeq = 8820;

  return {
    listProposals(params?: ListProposalsQuery): Promise<ProposalListResponse> {
      const filtered = proposals
        .filter((p) => {
          if (params?.status && p.status !== params.status) return false;
          if (params?.plan_id && !p.affected_plan_ids.includes(params.plan_id)) return false;
          return true;
        })
        .map(cloneProposal);

      const limit = params?.limit ?? 20;
      const items = filtered.slice(0, limit);
      return Promise.resolve({
        items,
        next_cursor: null,
        has_more: filtered.length > limit,
        total_count: filtered.length,
      });
    },

    getProposal(proposalId: string): Promise<ProposalResponse> {
      const found = proposals.find((p) => p.proposal_id === proposalId);
      if (!found) {
        return Promise.reject(
          notFound(`/api/v1/proposals/${proposalId}`, `Proposal ${proposalId} not found.`),
        );
      }
      return Promise.resolve(cloneProposal(found));
    },

    acceptProposal(
      proposalId: string,
      payload?: AcceptProposalRequest,
    ): Promise<AcceptProposalResponse> {
      const validated = payload ? AcceptProposalRequestSchema.parse(payload) : {};
      const existing = proposals.find((p) => p.proposal_id === proposalId);
      if (!existing) {
        return Promise.reject(
          notFound(`/api/v1/proposals/${proposalId}/accept`, `Proposal ${proposalId} not found.`),
        );
      }
      if (existing.status !== 'pending' && existing.status !== 'escalated') {
        return Promise.reject(
          conflict(
            `/api/v1/proposals/${proposalId}/accept`,
            `Proposal ${proposalId} is already ${existing.status}.`,
          ),
        );
      }

      const now = new Date().toISOString();
      const updated: ProposalResponse = {
        ...existing,
        status: 'accepted',
        decision_note: validated.note ?? existing.decision_note,
        decided_at: now,
        updated_at: now,
      };
      proposals = proposals.map((p) => (p.proposal_id === proposalId ? updated : p));

      const updatedSessionIds = updated.diffs
        .map((d) => d.session_id)
        .filter((id): id is string => typeof id === 'string' && id.length > 0);

      return Promise.resolve({
        proposal: cloneProposal(updated),
        updated_plan_ids: [...updated.affected_plan_ids],
        updated_session_ids: updatedSessionIds,
      });
    },

    dismissProposal(
      proposalId: string,
      payload?: DismissProposalRequest,
    ): Promise<ProposalResponse> {
      const validated = payload ? DismissProposalRequestSchema.parse(payload) : {};
      const existing = proposals.find((p) => p.proposal_id === proposalId);
      if (!existing) {
        return Promise.reject(
          notFound(`/api/v1/proposals/${proposalId}/dismiss`, `Proposal ${proposalId} not found.`),
        );
      }
      if (existing.status !== 'pending' && existing.status !== 'escalated') {
        return Promise.reject(
          conflict(
            `/api/v1/proposals/${proposalId}/dismiss`,
            `Proposal ${proposalId} is already ${existing.status}.`,
          ),
        );
      }

      const now = new Date().toISOString();
      const updated: ProposalResponse = {
        ...existing,
        status: 'dismissed',
        decision_note: validated.reason ?? existing.decision_note,
        decided_at: now,
        updated_at: now,
      };
      proposals = proposals.map((p) => (p.proposal_id === proposalId ? updated : p));
      return Promise.resolve(cloneProposal(updated));
    },

    escalateProposal(
      proposalId: string,
      payload?: EscalateProposalRequest,
    ): Promise<EscalateProposalResponse> {
      if (payload) {
        EscalateProposalRequestSchema.parse(payload);
      }
      const existing = proposals.find((p) => p.proposal_id === proposalId);
      if (!existing) {
        return Promise.reject(
          notFound(`/api/v1/proposals/${proposalId}/escalate`, `Proposal ${proposalId} not found.`),
        );
      }
      if (existing.status !== 'pending' && existing.status !== 'escalated') {
        return Promise.reject(
          conflict(
            `/api/v1/proposals/${proposalId}/escalate`,
            `Proposal ${proposalId} cannot be escalated from ${existing.status}.`,
          ),
        );
      }

      const now = new Date().toISOString();
      const conversationId = existing.escalated_conversation_id ?? `conv-${++convSeq}`;
      const updated: ProposalResponse = {
        ...existing,
        status: 'escalated',
        escalated_conversation_id: conversationId,
        updated_at: now,
      };
      proposals = proposals.map((p) => (p.proposal_id === proposalId ? updated : p));

      return Promise.resolve({
        proposal: cloneProposal(updated),
        conversation_id: conversationId,
      });
    },
  };
}
