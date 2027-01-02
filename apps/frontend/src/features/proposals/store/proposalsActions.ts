import type { Ref } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import type { ProposalsApi } from '../api';
import type {
  AcceptProposalRequest,
  AcceptProposalResponse,
  DismissProposalRequest,
  EscalateProposalRequest,
  EscalateProposalResponse,
  ListProposalsQuery,
  ProposalResponse,
} from '../types';

export type ProposalBusyAction = 'accept' | 'dismiss' | 'escalate';

export interface ProposalsStoreState {
  readonly proposals: Ref<ProposalResponse[]>;
  readonly loading: Ref<boolean>;
  readonly error: Ref<string | null>;
  readonly actionError: Ref<string | null>;
  readonly inFlightActions: Ref<Map<string, ProposalBusyAction>>;
  readonly lastDecisionResult: Ref<AcceptProposalResponse | null>;
}

export function formatProposalError(err: unknown): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return 'Unable to process training proposal. Please try again.';
}

export function isDecidableProposalStatus(status: ProposalResponse['status']): boolean {
  return status === 'pending' || status === 'escalated';
}

function setBusyAction(
  inFlightActions: Ref<Map<string, ProposalBusyAction>>,
  proposalId: string,
  action: ProposalBusyAction | null,
): void {
  const next = new Map(inFlightActions.value);
  if (action === null) {
    next.delete(proposalId);
  } else {
    next.set(proposalId, action);
  }
  inFlightActions.value = next;
}

function upsertProposal(proposals: Ref<ProposalResponse[]>, updated: ProposalResponse): void {
  const exists = proposals.value.some((p) => p.proposal_id === updated.proposal_id);
  if (exists) {
    proposals.value = proposals.value.map((p) =>
      p.proposal_id === updated.proposal_id ? updated : p,
    );
  } else {
    proposals.value = [updated, ...proposals.value];
  }
}

interface ProposalActionSpec<TResult> {
  readonly action: ProposalBusyAction;
  readonly proposalId: string;
  readonly requireDecidable: boolean;
  readonly run: () => Promise<TResult>;
  readonly onSuccess: (result: TResult) => void;
}

async function runProposalAction<TResult>(
  state: ProposalsStoreState,
  spec: ProposalActionSpec<TResult>,
): Promise<TResult | null> {
  if (state.inFlightActions.value.has(spec.proposalId)) {
    return null;
  }
  if (spec.requireDecidable) {
    const existing = state.proposals.value.find((p) => p.proposal_id === spec.proposalId);
    if (existing && !isDecidableProposalStatus(existing.status)) {
      return null;
    }
  }

  state.actionError.value = null;
  setBusyAction(state.inFlightActions, spec.proposalId, spec.action);
  try {
    const result = await spec.run();
    spec.onSuccess(result);
    return result;
  } catch (err: unknown) {
    state.actionError.value = formatProposalError(err);
    throw err;
  } finally {
    setBusyAction(state.inFlightActions, spec.proposalId, null);
  }
}

/** Creates async inbox loading and idempotent triage actions for `useProposalsStore`. */
export function createProposalsActions(proposalsApi: ProposalsApi, state: ProposalsStoreState) {
  async function fetchProposals(params?: ListProposalsQuery): Promise<void> {
    state.loading.value = true;
    state.error.value = null;
    try {
      const response = await proposalsApi.listProposals({ limit: 50, ...params });
      state.proposals.value = response.items;
    } catch (err: unknown) {
      state.error.value = formatProposalError(err);
    } finally {
      state.loading.value = false;
    }
  }

  function acceptProposal(
    proposalId: string,
    payload?: AcceptProposalRequest,
  ): Promise<AcceptProposalResponse | null> {
    return runProposalAction(state, {
      action: 'accept',
      proposalId,
      requireDecidable: true,
      run: () => proposalsApi.acceptProposal(proposalId, payload),
      onSuccess: (result) => {
        upsertProposal(state.proposals, result.proposal);
        state.lastDecisionResult.value = result;
      },
    });
  }

  function dismissProposal(
    proposalId: string,
    payload?: DismissProposalRequest,
  ): Promise<ProposalResponse | null> {
    return runProposalAction(state, {
      action: 'dismiss',
      proposalId,
      requireDecidable: true,
      run: () => proposalsApi.dismissProposal(proposalId, payload),
      onSuccess: (updated) => {
        upsertProposal(state.proposals, updated);
      },
    });
  }

  function escalateProposal(
    proposalId: string,
    payload?: EscalateProposalRequest,
  ): Promise<EscalateProposalResponse | null> {
    return runProposalAction(state, {
      action: 'escalate',
      proposalId,
      requireDecidable: false,
      run: () => proposalsApi.escalateProposal(proposalId, payload),
      onSuccess: (result) => {
        upsertProposal(state.proposals, result.proposal);
      },
    });
  }

  return { fetchProposals, acceptProposal, dismissProposal, escalateProposal };
}
