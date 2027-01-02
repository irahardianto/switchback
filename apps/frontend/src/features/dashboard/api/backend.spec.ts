import { describe, expect, it, vi } from 'vitest';
import type { ApiClient, RequestOptions } from '@/lib/apiClient';
import { createBackendDashboardApi } from './backend';

function createStubClient() {
  const get = vi.fn<(path: string, options?: RequestOptions) => Promise<unknown>>();
  const post =
    vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const put = vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const patch =
    vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const del = vi
    .fn<(path: string, options?: RequestOptions) => Promise<void>>()
    .mockResolvedValue(undefined);
  const postForm =
    vi.fn<(path: string, formData: FormData, options?: RequestOptions) => Promise<unknown>>();
  const openStream = vi.fn<ApiClient['openStream']>();

  const client: ApiClient = {
    get: <T>(path: string, options?: RequestOptions) =>
      (options !== undefined ? get(path, options) : get(path)) as Promise<T>,
    post: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? post(path, body, options) : post(path, body)) as Promise<T>,
    put: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? put(path, body, options) : put(path, body)) as Promise<T>,
    patch: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? patch(path, body, options) : patch(path, body)) as Promise<T>,
    delete: (path: string, options?: RequestOptions) =>
      options !== undefined ? del(path, options) : del(path),
    postForm: <T>(path: string, formData: FormData, options?: RequestOptions) =>
      (options !== undefined
        ? postForm(path, formData, options)
        : postForm(path, formData)) as Promise<T>,
    openStream: (path: string, body: unknown, options?: RequestOptions) =>
      options !== undefined ? openStream(path, body, options) : openStream(path, body),
  };

  return { client, get, post };
}

describe('createBackendDashboardApi', () => {
  it('fetches and parses unified schedule with completed activity duration_min via Zod', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({
      start_date: '2026-12-28',
      end_date: '2027-01-03',
      weekly_budget_load: 420,
      weekly_planned_load: 395,
      weekly_completed_load: 212.5,
      days: [
        {
          date: '2026-12-29',
          readiness_score: 72,
          daily_budget_load: 65,
          planned_load: 55,
          completed_load: 52,
          has_conflict: false,
          conflict_reason: null,
          sessions: [],
          completed_activities: [
            {
              activity_id: 'act-101',
              sport: 'running',
              name: 'Morning Easy Run',
              duration_min: 48,
              training_load: 52,
            },
          ],
        },
      ],
    });

    const api = createBackendDashboardApi(client);
    const schedule = await api.getSchedule();

    expect(schedule.weekly_budget_load).toBe(420);
    expect(schedule.days[0]?.completed_activities[0]?.duration_min).toBe(48);
    expect(get).toHaveBeenCalledWith('/api/v1/plans/schedule', { query: {} });
  });

  it('accepts proposals containing null optional fields and nullish session_id inside diff snapshots', async () => {
    const { client, get } = createStubClient();
    const baseProposal = {
      proposal_id: 'prop-coach-1',
      status: 'pending',
      trigger: 'coach',
      severity: 'rest',
      title: 'Swap to easy run',
      situational_brief: 'HRV dipped.',
      rationale: 'Keep load controlled.',
      recommended_action: 'swap_rest',
      decision_layer: 'mock',
      risk_scores: {
        overtraining_risk: 0.85,
        missed_key_session: 0.15,
        schedule_conflict: 0.3,
        confidence: 0.82,
      },
      affected_plan_ids: ['plan-1'],
      diffs: [
        {
          diff_id: 'diff-1',
          operation: 'add_session',
          plan_id: 'plan-1',
          plan_priority: 'primary',
          session_id: null,
          before: null,
          after: {
            date: null,
            title: 'Easy Aerobic Zone 2',
            intensity: 'easy',
            planned_duration_min: 35,
            planned_load: null,
          },
        },
        {
          diff_id: 'diff-2',
          operation: 'add_session',
          plan_id: 'plan-1',
          plan_priority: 'supporting',
          before: null,
          after: {
            date: '2027-01-01',
            title: 'Mobility Flow',
            intensity: 'recovery',
            planned_duration_min: 20,
            planned_load: 8,
          },
        },
      ],
      escalated_conversation_id: null,
      decision_note: null,
      decided_at: null,
      expires_at: '2027-01-01T10:59:59Z',
      created_at: '2026-12-31T08:10:03Z',
      updated_at: '2026-12-31T08:10:03Z',
    };
    get.mockResolvedValue({
      items: [baseProposal],
      next_cursor: null,
      has_more: false,
      total_count: 1,
    });

    const api = createBackendDashboardApi(client);
    const res = await api.listPendingProposals();

    expect(res.items[0]?.diffs[0]?.session_id).toBeNull();
    expect(res.items[0]?.diffs[1]?.session_id).toBeUndefined();
    expect(res.items[0]?.diffs[0]?.after?.date).toBeNull();
    expect(res.items[0]?.diffs[0]?.after?.planned_load).toBeNull();

    get.mockResolvedValueOnce({
      items: [{ ...baseProposal, severity: 'positive' }],
      next_cursor: null,
      has_more: false,
      total_count: 1,
    });
    await expect(api.listPendingProposals()).rejects.toThrow();

    get.mockResolvedValueOnce({
      items: [{ ...baseProposal, expires_at: null }],
      next_cursor: null,
      has_more: false,
      total_count: 1,
    });
    await expect(api.listPendingProposals()).rejects.toThrow();
  });

  it('rejects malformed sync status payloads at boundary', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({ is_running: 'nope' });

    const api = createBackendDashboardApi(client);
    await expect(api.getSyncStatus()).rejects.toThrow();
  });

  it('triggers manual sync and accepts proposals via REST endpoints', async () => {
    const { client, post } = createStubClient();
    post.mockResolvedValueOnce({
      job_id: 'sync-1',
      trigger: 'manual',
      provider: 'garmin_personal_api',
      status: 'completed',
      started_at: '2026-12-31T08:10:00Z',
      completed_at: '2026-12-31T08:10:03Z',
      duration_ms: 3000,
      date_range: { start_date: '2026-12-24', end_date: '2026-12-31' },
      counts: {
        wellness_days_upserted: 7,
        activities_upserted: 2,
        streams_parsed: 2,
        benchmarks_updated: 1,
        proposals_created: 1,
      },
      triage: null,
      warnings: [],
      error_message: null,
    });

    const api = createBackendDashboardApi(client);
    const syncJob = await api.triggerSync({ backfill_days: 7 });
    expect(syncJob.status).toBe('completed');
    expect(post).toHaveBeenCalledWith('/api/v1/sync', { backfill_days: 7 });
  });

  it('covers overview, trends, wellness, plans, benchmarks, proposal actions, and recent activities', async () => {
    const { createMockDashboardApi } = await import('./mock');
    const mockApi = createMockDashboardApi();
    const overview = await mockApi.getReadinessOverview();
    const trends = await mockApi.getReadinessTrends(14);
    const wellness = await mockApi.getWellness();
    const plans = await mockApi.listActivePlans();
    const firstPlan = plans.items[0];
    if (!firstPlan) throw new Error('Expected active plan');
    const benchmarks = await mockApi.getPlanBenchmarks(firstPlan.plan_id);
    const activities = await mockApi.listRecentActivities(3);
    const proposals = await mockApi.listPendingProposals();
    const firstProposal = proposals.items[0];
    if (!firstProposal) throw new Error('Expected pending proposal');
    const escalated = await mockApi.escalateProposal(firstProposal.proposal_id, 'why?');
    const accepted = await mockApi.acceptProposal(firstProposal.proposal_id, 'ok');
    const dismissedApi = createMockDashboardApi();
    const dismissed = await dismissedApi.dismissProposal(firstProposal.proposal_id, 'skip');

    const { client, get, post } = createStubClient();
    get
      .mockResolvedValueOnce(overview)
      .mockResolvedValueOnce(trends)
      .mockResolvedValueOnce(wellness)
      .mockResolvedValueOnce(plans)
      .mockResolvedValueOnce(benchmarks)
      .mockResolvedValueOnce(activities);
    post
      .mockResolvedValueOnce(accepted)
      .mockResolvedValueOnce(dismissed)
      .mockResolvedValueOnce(escalated);

    const api = createBackendDashboardApi(client);
    await expect(api.getReadinessOverview('2026-12-31')).resolves.toMatchObject({
      score: overview.score,
    });
    await expect(api.getReadinessTrends(14)).resolves.toMatchObject({ days: trends.days });
    await expect(
      api.getWellness({ start_date: '2026-12-01', end_date: '2026-12-31' }),
    ).resolves.toMatchObject({ items: wellness.items });
    await expect(api.listActivePlans()).resolves.toMatchObject({ items: plans.items });
    await expect(api.getPlanBenchmarks(firstPlan.plan_id)).resolves.toMatchObject({
      plan_id: firstPlan.plan_id,
    });
    await expect(api.listRecentActivities(3)).resolves.toMatchObject({
      total_count: activities.total_count,
    });
    await expect(api.acceptProposal(firstProposal.proposal_id, 'ok')).resolves.toMatchObject({
      updated_plan_ids: accepted.updated_plan_ids,
    });
    await expect(api.dismissProposal(firstProposal.proposal_id, 'skip')).resolves.toMatchObject({
      status: 'dismissed',
    });
    await expect(api.escalateProposal(firstProposal.proposal_id, 'why?')).resolves.toMatchObject({
      conversation_id: escalated.conversation_id,
    });
  });

  it('supports configureBackfill, updateBackfill, and getHistoryCoverage in backend and mock adapters', async () => {
    const { ApiProblemError } = await import('@/lib/apiClient');
    const { createMockDashboardApi } = await import('./mock');
    const mockApi = createMockDashboardApi();

    const initialCov = await mockApi.getHistoryCoverage();
    expect(initialCov?.years_covered).toEqual([2026]);
    await expect(mockApi.updateBackfill({ action: 'pause' })).rejects.toThrow();

    const configured = await mockApi.configureBackfill({ horizon_days: 365 });
    expect(configured.status).toBe('in_progress');
    expect(configured.chunks_total).toBe(6);

    const paused = await mockApi.updateBackfill({ action: 'pause' });
    expect(paused.status).toBe('paused');
    const resumed = await mockApi.updateBackfill({ action: 'resume' });
    expect(resumed.status).toBe('in_progress');

    await mockApi.triggerSync({
      start_date: '2026-09-21',
      end_date: '2026-11-19',
      historical_backfill: true,
      include_fit_streams: false,
    });
    const grownCov = await mockApi.getHistoryCoverage();
    expect(grownCov?.total_activities).toBeGreaterThan(initialCov?.total_activities ?? 0);

    const cancelled = await mockApi.updateBackfill({ action: 'cancel' });
    expect(cancelled.status).toBe('cancelled');
    expect(cancelled.background_assist).toBe(false);

    const stubPatch = vi.fn().mockResolvedValue(paused);
    const { client, get, post } = createStubClient();
    const fullClient: ApiClient = { ...client, patch: stubPatch as ApiClient['patch'] };
    post.mockResolvedValueOnce(configured);
    get.mockResolvedValueOnce({ coverage: grownCov });
    get.mockRejectedValueOnce(
      new ApiProblemError({
        status: 404,
        problemType: 'urn:switchback:problem:not-found',
        title: 'Not Found',
        detail: 'Missing',
        instance: '/api/v1/telemetry/comparisons',
        correlationId: 'c-404',
      }),
    );

    const backendApi = createBackendDashboardApi(fullClient);
    await expect(backendApi.configureBackfill({ horizon_days: 365 })).resolves.toEqual(configured);
    await expect(backendApi.updateBackfill({ action: 'pause' })).resolves.toEqual(paused);
    await expect(backendApi.getHistoryCoverage()).resolves.toEqual(grownCov);
    await expect(backendApi.getHistoryCoverage()).resolves.toBeNull();

    // Cover mock validation / 409 guards / 42d reset
    const guardApi = createMockDashboardApi();
    await guardApi.configureBackfill({ horizon_days: 90 });
    await expect(guardApi.updateBackfill({})).rejects.toThrow(/action or background_assist/);
    await expect(guardApi.updateBackfill({ action: 'resume' })).resolves.toMatchObject({
      status: 'in_progress',
    });
    await guardApi.updateBackfill({ action: 'pause' });
    await expect(guardApi.updateBackfill({ action: 'pause' })).resolves.toMatchObject({
      status: 'paused',
    });
    await guardApi.updateBackfill({ action: 'cancel' });
    await expect(guardApi.updateBackfill({ action: 'cancel' })).resolves.toMatchObject({
      status: 'cancelled',
      background_assist: false,
    });
    await expect(guardApi.updateBackfill({ action: 'resume' })).rejects.toThrow(/paused/);
    await expect(guardApi.updateBackfill({ action: 'pause' })).rejects.toThrow(/active/);
    await expect(guardApi.configureBackfill({ horizon_days: 42 })).resolves.toMatchObject({
      horizon_days: 42,
      background_assist: false,
    });
  });
});
