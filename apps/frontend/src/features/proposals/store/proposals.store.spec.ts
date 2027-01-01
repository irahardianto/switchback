import { describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import { PROPOSALS_API_KEY } from '../api';
import type { ProposalsApi } from '../api';
import { createMockProposalsApi } from '../api/mock';
import { useProposalsStore } from './proposals.store';

const DummyRoot = { template: '<div />' };

function setupStoreWithApi(api: ProposalsApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const app = createApp(DummyRoot);
  app.use(pinia);
  app.provide(PROPOSALS_API_KEY, api);
  const store = app.runWithContext(() => useProposalsStore());
  return { store, app };
}

describe('useProposalsStore', () => {
  it('throws a clear error when PROPOSALS_API_KEY is not provided', () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp(DummyRoot);
    app.use(pinia);

    expect(() => app.runWithContext(() => useProposalsStore())).toThrow(
      /PROPOSALS_API_KEY not provided/,
    );
  });

  it('loads proposals and filters by pending, accepted, dismissed, and all', async () => {
    const mockApi = createMockProposalsApi();
    const { store } = setupStoreWithApi(mockApi);

    await store.fetchProposals();

    expect(store.loading).toBe(false);
    expect(store.pendingCount).toBe(1);
    expect(store.acceptedCount).toBe(1);
    expect(store.dismissedCount).toBe(1);
    expect(store.totalCount).toBe(3);
    expect(store.filteredProposals).toHaveLength(1);
    expect(store.activeBriefProposal?.proposal_id).toBe('prop-001');

    store.setFilter('accepted');
    expect(store.filteredProposals).toHaveLength(1);
    expect(store.filteredProposals[0]?.status).toBe('accepted');

    store.setFilter('dismissed');
    expect(store.filteredProposals).toHaveLength(1);
    expect(store.filteredProposals[0]?.status).toBe('dismissed');

    store.setFilter('all');
    expect(store.filteredProposals).toHaveLength(3);
  });

  it('enforces idempotency guard against concurrent double-click accept calls', async () => {
    const mockApi = createMockProposalsApi();
    let resolveAccept!: (value: Awaited<ReturnType<ProposalsApi['acceptProposal']>>) => void;
    const realAccept = mockApi.acceptProposal.bind(mockApi);
    const acceptSpy = vi.spyOn(mockApi, 'acceptProposal').mockImplementation(
      (id, payload) =>
        new Promise((resolve) => {
          resolveAccept = (res) => {
            resolve(res);
          };
          void realAccept(id, payload).then(resolveAccept);
        }),
    );

    const { store } = setupStoreWithApi(mockApi);
    await store.fetchProposals();

    const first = store.acceptProposal('prop-001');
    expect(store.isProposalBusy('prop-001')).toBe(true);
    expect(store.getBusyAction('prop-001')).toBe('accept');

    // Second concurrent click must be ignored by idempotency guard.
    const second = await store.acceptProposal('prop-001');
    expect(second).toBeNull();
    expect(acceptSpy).toHaveBeenCalledTimes(1);

    const res = await first;
    expect(res?.proposal.status).toBe('accepted');
    expect(store.isProposalBusy('prop-001')).toBe(false);
    expect(store.pendingCount).toBe(0);

    // Subsequent accept after settlement is also short-circuited.
    const third = await store.acceptProposal('prop-001');
    expect(third).toBeNull();
    expect(acceptSpy).toHaveBeenCalledTimes(1);
  });

  it('escalates proposal to AI Coach while keeping it decidable', async () => {
    const mockApi = createMockProposalsApi();
    const { store } = setupStoreWithApi(mockApi);
    await store.fetchProposals();

    const escalated = await store.escalateProposal('prop-001', {
      message: 'Can we move threshold to Friday instead?',
    });

    expect(escalated?.conversation_id).toContain('conv-');
    expect(escalated?.proposal.status).toBe('escalated');
    expect(store.pendingCount).toBe(1);

    await store.dismissProposal('prop-001', { reason: 'Will rest instead.' });
    expect(store.pendingCount).toBe(0);
    expect(store.dismissedCount).toBe(2);
  });

  it('captures fetch error cleanly', async () => {
    const mockApi = createMockProposalsApi();
    vi.spyOn(mockApi, 'listProposals').mockRejectedValue(
      new ApiProblemError({
        status: 500,
        problemType: 'urn:switchback:problem:internal-error',
        title: 'Internal Server Error',
        detail: 'Unable to load proposals.',
        instance: '/api/v1/proposals',
        correlationId: 'corr-500',
      }),
    );

    const { store } = setupStoreWithApi(mockApi);
    await store.fetchProposals();

    expect(store.loading).toBe(false);
    expect(store.error).toBe('Unable to load proposals.');
  });
});
