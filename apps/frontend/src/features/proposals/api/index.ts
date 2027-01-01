import type { InjectionKey } from 'vue';
import type { ApiClient } from '@/lib/apiClient';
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
import { createBackendProposalsApi } from './backend';
import { createMockProposalsApi } from './mock';

/** Abstract adaptive proposals inbox and triage API contract. */
export interface ProposalsApi {
  listProposals(params?: ListProposalsQuery): Promise<ProposalListResponse>;
  getProposal(proposalId: string): Promise<ProposalResponse>;
  acceptProposal(
    proposalId: string,
    payload?: AcceptProposalRequest,
  ): Promise<AcceptProposalResponse>;
  dismissProposal(proposalId: string, payload?: DismissProposalRequest): Promise<ProposalResponse>;
  escalateProposal(
    proposalId: string,
    payload?: EscalateProposalRequest,
  ): Promise<EscalateProposalResponse>;
}

/** Vue dependency injection key for `ProposalsApi`. */
export const PROPOSALS_API_KEY: InjectionKey<ProposalsApi> = Symbol('switchback:proposals-api');

/**
 * Creates the configured `ProposalsApi` implementation based on `VITE_API_MODE`.
 *
 * @param mode - `'backend'` for live REST or `'mock'` for deterministic in-memory proposals.
 * @param client - Shared `ApiClient` instance used by the backend adapter.
 */
export function createProposalsApi(mode: 'backend' | 'mock', client: ApiClient): ProposalsApi {
  if (mode === 'mock') {
    return createMockProposalsApi();
  }
  return createBackendProposalsApi(client);
}
