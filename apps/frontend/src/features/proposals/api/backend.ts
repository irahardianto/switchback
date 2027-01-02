import type { ApiClient } from '@/lib/apiClient';
import {
  AcceptProposalRequestSchema,
  AcceptProposalResponseSchema,
  DismissProposalRequestSchema,
  EscalateProposalRequestSchema,
  EscalateProposalResponseSchema,
  ProposalListResponseSchema,
  ProposalResponseSchema,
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

function buildProposalQuery(params?: ListProposalsQuery): Record<string, string | number> {
  return {
    ...(params?.status !== undefined ? { status: params.status } : {}),
    ...(params?.plan_id !== undefined ? { plan_id: params.plan_id } : {}),
    ...(params?.limit !== undefined ? { limit: params.limit } : {}),
    ...(params?.cursor !== undefined ? { cursor: params.cursor } : {}),
  };
}

class BackendProposalsApi implements ProposalsApi {
  constructor(private readonly client: ApiClient) {}

  async listProposals(params?: ListProposalsQuery): Promise<ProposalListResponse> {
    const query = buildProposalQuery(params);
    const data: unknown = await this.client.get(
      '/api/v1/proposals',
      Object.keys(query).length > 0 ? { query } : undefined,
    );
    return ProposalListResponseSchema.parse(data);
  }

  async getProposal(proposalId: string): Promise<ProposalResponse> {
    const data: unknown = await this.client.get(
      `/api/v1/proposals/${encodeURIComponent(proposalId)}`,
    );
    return ProposalResponseSchema.parse(data);
  }

  async acceptProposal(
    proposalId: string,
    payload?: AcceptProposalRequest,
  ): Promise<AcceptProposalResponse> {
    const validated = payload ? AcceptProposalRequestSchema.parse(payload) : {};
    const data: unknown = await this.client.post(
      `/api/v1/proposals/${encodeURIComponent(proposalId)}/accept`,
      validated,
    );
    return AcceptProposalResponseSchema.parse(data);
  }

  async dismissProposal(
    proposalId: string,
    payload?: DismissProposalRequest,
  ): Promise<ProposalResponse> {
    const validated = payload ? DismissProposalRequestSchema.parse(payload) : {};
    const data: unknown = await this.client.post(
      `/api/v1/proposals/${encodeURIComponent(proposalId)}/dismiss`,
      validated,
    );
    return ProposalResponseSchema.parse(data);
  }

  async escalateProposal(
    proposalId: string,
    payload?: EscalateProposalRequest,
  ): Promise<EscalateProposalResponse> {
    const validated = payload ? EscalateProposalRequestSchema.parse(payload) : {};
    const data: unknown = await this.client.post(
      `/api/v1/proposals/${encodeURIComponent(proposalId)}/escalate`,
      validated,
    );
    return EscalateProposalResponseSchema.parse(data);
  }
}

/**
 * Creates the production `ProposalsApi` adapter backed by `ApiClient` and Zod validation.
 *
 * @param client - Shared centralized HTTP client.
 */
export function createBackendProposalsApi(client: ApiClient): ProposalsApi {
  return new BackendProposalsApi(client);
}
