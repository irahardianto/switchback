import { describe, expect, it, vi } from 'vitest';
import type { ApiClient, RequestOptions } from '@/lib/apiClient';
import { createBackendPlansApi } from './backend';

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

  return { client, get, post, put, patch, del };
}

const VALID_PLAN_DETAIL = {
  plan_id: 'plan-hm-2027',
  title: 'Sub-1:45 Half Marathon',
  kind: 'date_bound',
  priority: 'primary',
  status: 'active',
  sports: ['running'],
  start_date: '2026-12-01',
  target_date: '2027-04-18',
  goal_metric: {
    metric_type: 'race_time_sec',
    distance_label: 'Half Marathon',
    target_value: 6300,
    unit: 'sec',
  },
  weekly_target_hours: 6.0,
  weekly_target_load: 320.0,
  progress_pct: 28.0,
  adherence_pct: 88.0,
  current_phase: 'Base Build',
  notes: null,
  sessions: [],
  created_at: '2026-12-01T00:00:00Z',
  updated_at: '2026-12-31T08:00:00Z',
};

describe('createBackendPlansApi', () => {
  it('lists plans with optional query filters and validates response schema', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({ items: [VALID_PLAN_DETAIL] });
    const api = createBackendPlansApi(client);

    const res = await api.listPlans({ status: 'active', kind: 'date_bound' });
    expect(res.items).toHaveLength(1);
    expect(res.items[0]?.title).toBe('Sub-1:45 Half Marathon');
    expect(get).toHaveBeenCalledWith('/api/v1/plans', {
      query: { status: 'active', kind: 'date_bound' },
    });
  });

  it('rejects invalid plan creation payloads before sending HTTP request', async () => {
    const { client, post } = createStubClient();
    const api = createBackendPlansApi(client);

    await expect(
      api.createPlan({
        title: 'Invalid Date-Bound Plan',
        kind: 'date_bound',
        priority: 'primary',
        sports: ['running'],
        start_date: '2026-12-01',
        target_date: null,
        weekly_target_hours: 5,
        weekly_target_load: 250,
      }),
    ).rejects.toThrow(/Target date is required/i);

    expect(post).not.toHaveBeenCalled();
  });

  it('promotes plan priority via PUT /api/v1/plans/{plan_id}/priority', async () => {
    const { client, put } = createStubClient();
    put.mockResolvedValue(VALID_PLAN_DETAIL);
    const api = createBackendPlansApi(client);

    const updated = await api.updatePlanPriority('plan-hm-2027', 'primary');
    expect(updated.priority).toBe('primary');
    expect(put).toHaveBeenCalledWith('/api/v1/plans/plan-hm-2027/priority', {
      priority: 'primary',
    });
  });

  it('parses unified weekly schedule with completed activity duration_min and rejects malformed days', async () => {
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
              name: 'Morning Easy Run',
              sport: 'running',
              duration_min: 48,
              distance_m: 8200,
              training_load: 52,
              matched_session_id: null,
            },
          ],
        },
      ],
    });
    const api = createBackendPlansApi(client);

    const schedule = await api.getSchedule({ start_date: '2026-12-28', end_date: '2027-01-03' });
    expect(schedule.weekly_budget_load).toBe(420);
    expect(schedule.days[0]?.completed_activities[0]?.duration_min).toBe(48);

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
              name: 'Morning Easy Run',
              sport: 'running',
              duration_sec: 2880,
              training_load: 52,
            },
          ],
        },
      ],
    });
    await expect(api.getSchedule()).rejects.toThrow();

    get.mockResolvedValue({ start_date: 'bad-date' });
    await expect(api.getSchedule()).rejects.toThrow();
  });

  it('fetches deterministic telemetry benchmarks', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({
      computed_at: '2026-12-31T08:10:03Z',
      running: { vdot: 48.6, source_method: 'vdot', predictions: [] },
      cycling: { estimated_ftp_watts: 268, w_per_kg: 3.7, power_curve: [] },
      swimming: {
        critical_swim_speed_sec_per_100m: 106,
        projected_400m_sec: 416,
        projected_1500m_sec: 1625,
        projected_1900m_sec: 2070,
      },
      general_health: {
        vo2_max_latest: 53.2,
        vo2_max_delta_30d: 0.9,
        zone2_weekly_minutes: 184,
        hrv_stability_index: 0.82,
      },
    });
    const api = createBackendPlansApi(client);

    const benchmarks = await api.getTelemetryBenchmarks();
    expect(benchmarks.running?.vdot).toBe(48.6);
    expect(get).toHaveBeenCalledWith('/api/v1/telemetry/benchmarks');
  });

  it('covers getPlan, createPlan, updatePlan, deletePlan, getPlanBenchmarks, and updateSession', async () => {
    const { createMockPlansApi } = await import('./mock');
    const mockPlans = createMockPlansApi();
    const benchmarks = await mockPlans.getPlanBenchmarks('plan-hm-2027');

    const { client, get, post, patch, del } = createStubClient();
    get.mockResolvedValueOnce(VALID_PLAN_DETAIL).mockResolvedValueOnce(benchmarks);
    post.mockResolvedValueOnce(VALID_PLAN_DETAIL);
    patch.mockResolvedValueOnce(VALID_PLAN_DETAIL).mockResolvedValueOnce({
      session_id: 'sess-1',
      plan_id: 'plan-hm-2027',
      date: '2026-12-31',
      sport: 'running',
      title: 'Easy Shakeout',
      intensity: 'easy',
      planned_duration_min: 35,
      planned_load: 28,
      status: 'modified',
      description: null,
      matched_activity_id: null,
    });

    const api = createBackendPlansApi(client);
    await expect(api.getPlan('plan-hm-2027')).resolves.toMatchObject({ plan_id: 'plan-hm-2027' });
    await expect(
      api.createPlan({
        title: 'Ongoing Base',
        kind: 'ongoing',
        priority: 'supporting',
        sports: ['cycling'],
        start_date: '2026-12-01',
        target_date: null,
        weekly_target_hours: 4,
        weekly_target_load: 180,
      }),
    ).resolves.toMatchObject({ plan_id: 'plan-hm-2027' });
    await expect(api.updatePlan('plan-hm-2027', { title: 'Updated HM' })).resolves.toMatchObject({
      plan_id: 'plan-hm-2027',
    });
    await api.deletePlan('plan-hm-2027');
    expect(del).toHaveBeenCalledWith('/api/v1/plans/plan-hm-2027');
    await expect(api.getPlanBenchmarks('plan-hm-2027')).resolves.toMatchObject({
      plan_id: benchmarks.plan_id,
    });
    await expect(
      api.updateSession('plan-hm-2027', 'sess-1', { title: 'Easy Shakeout' }),
    ).resolves.toMatchObject({ session_id: 'sess-1' });
  });
});
