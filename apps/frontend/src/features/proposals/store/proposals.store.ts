import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { PROPOSALS_API_KEY } from '../api';
import type { AcceptProposalResponse, ProposalFilterStatus, ProposalResponse } from '../types';
import { createProposalsActions, isDecidableProposalStatus } from './proposalsActions';
import type { ProposalBusyAction } from './proposalsActions';

export type { ProposalBusyAction };

/** Pinia Setup Store managing adaptive proposal inbox, status filters, and idempotent triage actions. */
export const useProposalsStore = defineStore('proposals', () => {
  const api = inject(PROPOSALS_API_KEY);
  if (!api) {
    throw new Error(
      '[ProposalsStore] PROPOSALS_API_KEY not provided — call app.provide(PROPOSALS_API_KEY, ...) before accessing store.',
    );
  }

  const proposals = ref<ProposalResponse[]>([]);
  const activeFilter = ref<ProposalFilterStatus>('pending');
  const loading = ref(false);
  const error = ref<string | null>(null);
  const actionError = ref<string | null>(null);
  const inFlightActions = ref<Map<string, ProposalBusyAction>>(new Map());
  const lastDecisionResult = ref<AcceptProposalResponse | null>(null);

  const pendingProposals = computed(() =>
    proposals.value.filter((p) => isDecidableProposalStatus(p.status)),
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
  const isProposalBusy = (proposalId: string): boolean => inFlightActions.value.has(proposalId);
  const getBusyAction = (proposalId: string): ProposalBusyAction | null =>
    inFlightActions.value.get(proposalId) ?? null;
  const setFilter = (filter: ProposalFilterStatus): void => {
    activeFilter.value = filter;
  };

  const actions = createProposalsActions(api, {
    proposals,
    loading,
    error,
    actionError,
    inFlightActions,
    lastDecisionResult,
  });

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
    ...actions,
  };
});
