import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import { DASHBOARD_API_KEY } from '../api';
import type { DashboardApi } from '../api';
import { createMockDashboardApi } from '../api/mock';
import { useDashboardStore } from './dashboard.store';

const DummyRoot = { template: '<div />' };

function setupStore(api: DashboardApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const app = createApp(DummyRoot);
  app.use(pinia);
  app.provide(DASHBOARD_API_KEY, api);
  const store = app.runWithContext(() => useDashboardStore());
  return { store, app };
}

describe('useDashboardStore', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('throws a clear error when DASHBOARD_API_KEY is not provided', () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp(DummyRoot);
    app.use(pinia);

    expect(() => app.runWithContext(() => useDashboardStore())).toThrow(
      /DASHBOARD_API_KEY not provided/,
    );
  });

  it('loads dashboard sections, orders Primary plan first, and finds active proposal', async () => {
    const mockApi = createMockDashboardApi();
    const { store } = setupStore(mockApi);

    await store.loadDashboard();

    expect(store.readiness?.score).toBe(52);
    expect(store.sortedPlans[0]?.priority).toBe('primary');
    expect(store.activeProposal?.proposal_id).toBe('prop-001');
    expect(store.todayScheduleDay?.has_conflict).toBe(true);
    expect(store.recentActivities).toHaveLength(5);
  });

  it('accepts active proposal and updates today schedule conflict state', async () => {
    const mockApi = createMockDashboardApi();
    const { store } = setupStore(mockApi);
    await store.loadDashboard();

    await store.acceptProposal('prop-001');

    expect(store.activeProposal).toBeNull();
    expect(store.pendingProposalsCount).toBe(0);
    expect(store.todayScheduleDay?.has_conflict).toBe(false);
    expect(store.todayScheduleDay?.sessions[0]?.title).toBe('Easy Aerobic Zone 2');
  });

  it('handles 429 rate-limit cooldown countdown during manual sync', async () => {
    const mockApi = createMockDashboardApi();
    vi.spyOn(mockApi, 'triggerSync').mockRejectedValue(
      new ApiProblemError({
        status: 429,
        problemType: 'urn:switchback:problem:rate-limited',
        title: 'Too Many Requests',
        detail: 'Rate limit exceeded',
        instance: '/api/v1/sync',
        correlationId: 'corr-429',
        retryAfterSecs: 15,
      }),
    );

    const { store } = setupStore(mockApi);
    await expect(store.triggerSync()).rejects.toBeInstanceOf(ApiProblemError);

    expect(store.syncCooldownSecs).toBe(15);
    expect(store.syncError).toContain('15s');

    vi.advanceTimersByTime(5000);
    expect(store.syncCooldownSecs).toBe(10);

    vi.advanceTimersByTime(10_000);
    expect(store.syncCooldownSecs).toBe(0);
  });

  it('escalates proposal to Coach and returns conversation_id', async () => {
    const mockApi = createMockDashboardApi();
    const { store } = setupStore(mockApi);
    await store.loadDashboard();

    const conversationId = await store.escalateProposal('prop-001');
    expect(conversationId).toBe('conv-8821');
    expect(store.activeProposal?.status).toBe('escalated');
  });
});
