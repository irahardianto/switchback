import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { ApiProblemError } from '@/lib/apiClient';
import { PROPOSALS_API_KEY } from '../api';
import type {
  AcceptProposalRequest,
  AcceptProposalResponse,
  DismissProposalRequest,
  EscalateProposalRequest,
  EscalateProposalResponse,
  ListProposalsQuery,
  ProposalFilterStatus,
  ProposalResponse,
} from '../types';

export type ProposalBusyAction = 'accept' | 'dismiss' | 'escalate';

function formatProposalError(err: unknown): string {
  if (err instanceof ApiProblemError) {
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return 'Unable to process training proposal. Please try again.';
}

function isDecidableStatus(status: ProposalResponse['status']): boolean {
  return status === 'pending' || status === 'escalated';
}

/** Pinia Setup Store managing adaptive proposal inbox, status filters, and idempotent triage actions. */
export const useProposalsStore = defineStore('proposals', () => {
  const api = inject(PROPOSALS_API_KEY);
  if (!api) {
    throw new Error(
      '[ProposalsStore] PROPOSALS_API_KEY not provided — call app.provide(PROPOSALS_API_KEY, ...) before accessing store.',
    );
  }
  const proposalsApi = api;

  const proposals = ref<ProposalResponse[]>([]);
  const activeFilter = ref<ProposalFilterStatus>('pending');
  const loading = ref(false);
  const error = ref<string | null>(null);
  const actionError = ref<string | null>(null);
  const inFlightActions = ref<Map<string, ProposalBusyAction>>(new Map());
  const lastDecisionResult = ref<AcceptProposalResponse | null>(null);

  const pendingProposals = computed(() =>
    proposals.value.filter((p) => isDecidableStatus(p.status)),
  );
  const acceptedProposals = computed(() => proposals.value.filter((p) => p.status === 'accepted'));
  const dismissedProposals = computed(() =>
    proposals.value.filter((p) => p.status === 'dismissed'),
  );

  const pendingCount = computed(() => pendingProposals.value.length);
  const acceptedCount = computed(() => acceptedProposals.value.length);
  const dismissedCount = computed(() => dismissedProposals.value.length);
  const totalCount = computed(() => proposals.value.length);

  const filteredProposals = computed(() => {
    if (activeFilter.value === 'pending') return pendingProposals.value;
    if (activeFilter.value === 'accepted') return acceptedProposals.value;
    if (activeFilter.value === 'dismissed') return dismissedProposals.value;
    return proposals.value;
  });

  const activeBriefProposal = computed(() => pendingProposals.value[0] ?? null);

  function setBusyAction(proposalId: string, action: ProposalBusyAction | null): void {
    const next = new Map(inFlightActions.value);
    if (action === null) {
      next.delete(proposalId);
    } else {
      next.set(proposalId, action);
    }
    inFlightActions.value = next;
  }

  function isProposalBusy(proposalId: string): boolean {
    return inFlightActions.value.has(proposalId);
  }

  function getBusyAction(proposalId: string): ProposalBusyAction | null {
    return inFlightActions.value.get(proposalId) ?? null;
  }

  function upsertProposal(updated: ProposalResponse): void {
    const exists = proposals.value.some((p) => p.proposal_id === updated.proposal_id);
    if (exists) {
      proposals.value = proposals.value.map((p) =>
        p.proposal_id === updated.proposal_id ? updated : p,
      );
    } else {
      proposals.value = [updated, ...proposals.value];
    }
  }

  function setFilter(filter: ProposalFilterStatus): void {
    activeFilter.value = filter;
  }

  async function fetchProposals(params?: ListProposalsQuery): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      const response = await proposalsApi.listProposals({ limit: 50, ...params });
      proposals.value = response.items;
    } catch (err: unknown) {
      error.value = formatProposalError(err);
    } finally {
      loading.value = false;
    }
  }

  async function acceptProposal(
    proposalId: string,
    payload?: AcceptProposalRequest,
  ): Promise<AcceptProposalResponse | null> {
    // Idempotency guard: prevent duplicate concurrent clicks or re-accepting settled proposals.
    if (inFlightActions.value.has(proposalId)) {
      return null;
    }
    const existing = proposals.value.find((p) => p.proposal_id === proposalId);
    if (existing && !isDecidableStatus(existing.status)) {
      return null;
    }

    actionError.value = null;
    setBusyAction(proposalId, 'accept');
    try {
      const result = await proposalsApi.acceptProposal(proposalId, payload);
      upsertProposal(result.proposal);
      lastDecisionResult.value = result;
      return result;
    } catch (err: unknown) {
      actionError.value = formatProposalError(err);
      throw err;
    } finally {
      setBusyAction(proposalId, null);
    }
  }

  async function dismissProposal(
    proposalId: string,
    payload?: DismissProposalRequest,
  ): Promise<ProposalResponse | null> {
    if (inFlightActions.value.has(proposalId)) {
      return null;
    }
    const existing = proposals.value.find((p) => p.proposal_id === proposalId);
    if (existing && !isDecidableStatus(existing.status)) {
      return null;
    }

    actionError.value = null;
    setBusyAction(proposalId, 'dismiss');
    try {
      const updated = await proposalsApi.dismissProposal(proposalId, payload);
      upsertProposal(updated);
      return updated;
    } catch (err: unknown) {
      actionError.value = formatProposalError(err);
      throw err;
    } finally {
      setBusyAction(proposalId, null);
    }
  }

  async function escalateProposal(
    proposalId: string,
    payload?: EscalateProposalRequest,
  ): Promise<EscalateProposalResponse | null> {
    if (inFlightActions.value.has(proposalId)) {
      return null;
    }

    actionError.value = null;
    setBusyAction(proposalId, 'escalate');
    try {
      const result = await proposalsApi.escalateProposal(proposalId, payload);
      upsertProposal(result.proposal);
      return result;
    } catch (err: unknown) {
      actionError.value = formatProposalError(err);
      throw err;
    } finally {
      setBusyAction(proposalId, null);
    }
  }

  return {
    proposals,
    activeFilter,
    loading,
    error,
    actionError,
    lastDecisionResult,
    pendingProposals,
    acceptedProposals,
    dismissedProposals,
    pendingCount,
    acceptedCount,
    dismissedCount,
    totalCount,
    filteredProposals,
    activeBriefProposal,
    isProposalBusy,
    getBusyAction,
    setFilter,
    fetchProposals,
    acceptProposal,
    dismissProposal,
    escalateProposal,
  };
});
