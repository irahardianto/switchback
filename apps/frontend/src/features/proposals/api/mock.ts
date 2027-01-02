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
import { createInitialProposals } from './mockFixtures';

function cloneProposal(proposal: ProposalResponse): ProposalResponse {
  return structuredClone(proposal);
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

function matchesProposalFilter(proposal: ProposalResponse, params?: ListProposalsQuery): boolean {
  if (params?.status && proposal.status !== params.status) return false;
  if (params?.plan_id && !proposal.affected_plan_ids.includes(params.plan_id)) return false;
  return true;
}

class MockProposalsApi implements ProposalsApi {
  private proposals: ProposalResponse[] = createInitialProposals();
  private convSeq = 8820;

  private requireDecidable(
    proposalId: string,
    path: string,
    conflictMessage: (status: ProposalResponse['status']) => string,
  ): ProposalResponse | ApiProblemError {
    const existing = this.proposals.find((p) => p.proposal_id === proposalId);
    if (!existing) {
      return notFound(path, `Proposal ${proposalId} not found.`);
    }
    if (existing.status !== 'pending' && existing.status !== 'escalated') {
      return conflict(path, conflictMessage(existing.status));
    }
    return existing;
  }

  private replaceProposal(updated: ProposalResponse): void {
    this.proposals = this.proposals.map((p) =>
      p.proposal_id === updated.proposal_id ? updated : p,
    );
  }

  listProposals(params?: ListProposalsQuery): Promise<ProposalListResponse> {
    const filtered = this.proposals
      .filter((p) => matchesProposalFilter(p, params))
      .map(cloneProposal);
    const limit = params?.limit ?? 20;
    return Promise.resolve({
      items: filtered.slice(0, limit),
      next_cursor: null,
      has_more: filtered.length > limit,
      total_count: filtered.length,
    });
  }

  getProposal(proposalId: string): Promise<ProposalResponse> {
    const found = this.proposals.find((p) => p.proposal_id === proposalId);
    if (!found) {
      return Promise.reject(
        notFound(`/api/v1/proposals/${proposalId}`, `Proposal ${proposalId} not found.`),
      );
    }
    return Promise.resolve(cloneProposal(found));
  }

  acceptProposal(
    proposalId: string,
    payload?: AcceptProposalRequest,
  ): Promise<AcceptProposalResponse> {
    const validated = payload ? AcceptProposalRequestSchema.parse(payload) : {};
    const target = this.requireDecidable(
      proposalId,
      `/api/v1/proposals/${proposalId}/accept`,
      (status) => `Proposal ${proposalId} is already ${status}.`,
    );
    if (target instanceof ApiProblemError) return Promise.reject(target);

    const now = new Date().toISOString();
    const updated: ProposalResponse = {
      ...target,
      status: 'accepted',
      decision_note: validated.note ?? target.decision_note,
      decided_at: now,
      updated_at: now,
    };
    this.replaceProposal(updated);

    const updatedSessionIds = updated.diffs
      .map((d) => d.session_id)
      .filter((id): id is string => typeof id === 'string' && id.length > 0);

    return Promise.resolve({
      proposal: cloneProposal(updated),
      updated_plan_ids: [...updated.affected_plan_ids],
      updated_session_ids: updatedSessionIds,
    });
  }

  dismissProposal(proposalId: string, payload?: DismissProposalRequest): Promise<ProposalResponse> {
    const validated = payload ? DismissProposalRequestSchema.parse(payload) : {};
    const target = this.requireDecidable(
      proposalId,
      `/api/v1/proposals/${proposalId}/dismiss`,
      (status) => `Proposal ${proposalId} is already ${status}.`,
    );
    if (target instanceof ApiProblemError) return Promise.reject(target);

    const now = new Date().toISOString();
    const updated: ProposalResponse = {
      ...target,
      status: 'dismissed',
      decision_note: validated.reason ?? target.decision_note,
      decided_at: now,
      updated_at: now,
    };
    this.replaceProposal(updated);
    return Promise.resolve(cloneProposal(updated));
  }

  escalateProposal(
    proposalId: string,
    payload?: EscalateProposalRequest,
  ): Promise<EscalateProposalResponse> {
    if (payload) {
      EscalateProposalRequestSchema.parse(payload);
    }
    const target = this.requireDecidable(
      proposalId,
      `/api/v1/proposals/${proposalId}/escalate`,
      (status) => `Proposal ${proposalId} cannot be escalated from ${status}.`,
    );
    if (target instanceof ApiProblemError) return Promise.reject(target);

    const now = new Date().toISOString();
    const conversationId = target.escalated_conversation_id ?? `conv-${++this.convSeq}`;
    const updated: ProposalResponse = {
      ...target,
      status: 'escalated',
      escalated_conversation_id: conversationId,
      updated_at: now,
    };
    this.replaceProposal(updated);

    return Promise.resolve({
      proposal: cloneProposal(updated),
      conversation_id: conversationId,
    });
  }
}

/**
 * Creates a deterministic seeded `ProposalsApi` double for `VITE_API_MODE=mock` and Vitest tests.
 * Includes the realistic overtraining triage scenario (HRV -19.2%, 5.3h sleep, ACWR 1.42).
 */
export function createMockProposalsApi(): ProposalsApi {
  return new MockProposalsApi();
}
