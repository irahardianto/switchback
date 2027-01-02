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

  it('manages historical backfill lifecycle and refreshes coverage without throwing on advisory failure', async () => {
    const mockApi = createMockDashboardApi();
    const { store } = setupStore(mockApi);
    await store.loadSyncStatus();
    await store.loadHistoryCoverage();
    expect(store.historyCoverage?.years_covered).toEqual([2026]);

    vi.spyOn(mockApi, 'triggerSync').mockImplementation(() => new Promise(() => {}));
    await store.startBackfill(365, true);
    expect(store.backfillState?.status).toBe('in_progress');

    await store.pauseBackfill();
    expect(store.backfillState?.status).toBe('paused');

    await store.setBackfillBackgroundAssist(false);
    expect(store.backfillState?.background_assist).toBe(false);

    await store.resumeBackfill();
    expect(store.backfillState?.status).toBe('in_progress');

    await store.cancelBackfill();
    expect(store.backfillState?.status).toBe('cancelled');

    store.dismissBackfillCompletion();
    expect(store.backfillRunState.completionDismissed).toBe(true);

    const consoleErrorSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    vi.spyOn(mockApi, 'getHistoryCoverage').mockRejectedValue(new Error('offline'));
    await store.loadHistoryCoverage();
    expect(store.historyCoverage?.years_covered).toEqual([2026]);
    expect(consoleErrorSpy).toHaveBeenCalledWith(
      '[dashboardBackfill] Failed to refresh history coverage',
      expect.any(Error),
    );
    consoleErrorSpy.mockRestore();
  });

  it('aborts backfill runner into failed state when post-chunk getSyncStatus fails', async () => {
    const mockApi = createMockDashboardApi();
    const { store } = setupStore(mockApi);
    await store.loadSyncStatus();

    vi.spyOn(mockApi, 'getSyncStatus').mockRejectedValueOnce(new Error('status offline'));
    await store.startBackfill(365, true);
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();

    expect(store.backfillRunState.phase).toBe('failed');
    expect(store.backfillRunState.errorMessage).toBe('status offline');
  });

  it('covers retryFailedBackfillChunk, 42-day reset, and backfill mutation errors', async () => {
    const mockApi = createMockDashboardApi();
    const { store } = setupStore(mockApi);
    await store.loadSyncStatus();

    // 42-day configure hits idle/completed path without launching chunk runner
    await store.startBackfill(42, false);
    expect(store.backfillState?.horizon_days).toBe(42);
    expect(store.backfillRunState.phase).toBe('idle');

    // Completed fast-path when configureBackfill returns completed
    vi.spyOn(mockApi, 'configureBackfill').mockResolvedValueOnce({
      horizon_days: 365,
      status: 'completed',
      backfill_target_date: '2026-01-01',
      backfill_cursor_date: null,
      background_assist: false,
      chunks_completed: 6,
      chunks_total: 6,
      activities_imported: 120,
      wellness_days_imported: 365,
      earliest_synced_date: '2026-01-01',
      updated_at: '2026-12-31T00:00:00Z',
    });
    await store.startBackfill(365);
    expect(store.backfillRunState.phase).toBe('completed');

    // retryFailedBackfillChunk resumes when paused
    vi.spyOn(mockApi, 'triggerSync').mockImplementation(() => new Promise(() => {}));
    await store.startBackfill(365, true);
    await store.pauseBackfill();
    await store.retryFailedBackfillChunk();
    expect(store.backfillState?.status).toBe('in_progress');
    await store.retryFailedBackfillChunk();

    // Mutation error branches populate backfillError and reject
    vi.spyOn(mockApi, 'configureBackfill').mockRejectedValueOnce(new Error('cfg fail'));
    await expect(store.startBackfill(90)).rejects.toThrow('cfg fail');
    expect(store.backfillError).toBe('cfg fail');

    vi.spyOn(mockApi, 'updateBackfill').mockRejectedValueOnce(new Error('pause fail'));
    await expect(store.pauseBackfill()).rejects.toThrow('pause fail');
    vi.spyOn(mockApi, 'updateBackfill').mockRejectedValueOnce(new Error('resume fail'));
    await expect(store.resumeBackfill()).rejects.toThrow('resume fail');
    vi.spyOn(mockApi, 'updateBackfill').mockRejectedValueOnce(new Error('cancel fail'));
    await expect(store.cancelBackfill()).rejects.toThrow('cancel fail');
    vi.spyOn(mockApi, 'updateBackfill').mockRejectedValueOnce(new Error('assist fail'));
    await expect(store.setBackfillBackgroundAssist(true)).rejects.toThrow('assist fail');
  });
});
