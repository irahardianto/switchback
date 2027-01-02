import { describe, expect, it, vi } from 'vitest';
import type { ApiClient, RequestOptions } from '@/lib/apiClient';
import { createBackendReadinessApi } from './backend';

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

  return { client, get, post, patch, del };
}

describe('createBackendReadinessApi', () => {
  it('fetches and validates readiness overview via Zod', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({
      date: '2026-12-31',
      score: 52,
      status: 'caution',
      training_load: { ctl: 58.4, atl: 82.9, tsb: -24.5, acwr: 1.42, acwr_zone: 'elevated' },
      signals: {
        hrv_ms: 47.2,
        hrv_baseline_7d_ms: 54.1,
        hrv_baseline_30d_ms: 58.4,
        hrv_delta_pct: -19.2,
        resting_hr_bpm: 55,
        resting_hr_baseline_30d: 50.2,
        resting_hr_delta_bpm: 4.8,
        sleep_duration_min: 318,
        sleep_debt_hours_7d: 4.6,
        body_battery_morning: 58,
        stress_avg: 42,
      },
      triage: {
        decision_layer: 'jev',
        overtraining_risk: 0.78,
        missed_key_session: 0.12,
        schedule_conflict: 0.22,
        recommended_action: 'downgrade_today',
        confidence: 0.86,
        session_readiness_fit: 1.4,
      },
      active_life_events: [],
      factors: [{ code: 'hrv_suppression', impact: -18, summary: 'HRV dipped' }],
      pending_proposal_count: 1,
      computed_at: '2026-12-31T08:10:03Z',
    });

    const api = createBackendReadinessApi(client);
    const overview = await api.getOverview('2026-12-31');

    expect(overview.score).toBe(52);
    expect(overview.status).toBe('caution');
    expect(get).toHaveBeenCalledWith('/api/v1/readiness/overview', {
      query: { date: '2026-12-31' },
    });
  });

  it('rejects invalid readiness overview payloads at boundary', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({ date: '2026-12-31', score: 'not-a-number' });

    const api = createBackendReadinessApi(client);
    await expect(api.getOverview()).rejects.toThrow();
  });

  it('accepts nullable acwr and acwr_zone for histories under 28 days', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValueOnce({
      date: '2026-12-10',
      score: 68,
      status: 'balanced',
      training_load: { ctl: 24.1, atl: 31.0, tsb: -6.9, acwr: null, acwr_zone: null },
      signals: {
        hrv_ms: 56.0,
        hrv_baseline_7d_ms: 55.2,
        hrv_baseline_30d_ms: null,
        hrv_delta_pct: null,
        resting_hr_bpm: 51,
        resting_hr_baseline_30d: null,
        resting_hr_delta_bpm: null,
        sleep_duration_min: 440,
        sleep_debt_hours_7d: null,
        body_battery_morning: 74,
        stress_avg: 28,
      },
      triage: {
        decision_layer: 'deterministic',
        overtraining_risk: 0.15,
        missed_key_session: 0.1,
        schedule_conflict: 0.0,
        recommended_action: 'keep_plan',
        confidence: 0.72,
        session_readiness_fit: 4.1,
      },
      active_life_events: [],
      factors: [],
      pending_proposal_count: 0,
      computed_at: '2026-12-10T08:10:03Z',
    });
    get.mockResolvedValueOnce({
      days: 30,
      start_date: '2026-11-11',
      end_date: '2026-12-10',
      points: [
        {
          date: '2026-12-09',
          readiness_score: 66,
          status: 'balanced',
          ctl: 23.0,
          atl: 29.0,
          tsb: -6.0,
          acwr: null,
          daily_load: 30.0,
          hrv_ms: 55.0,
          hrv_baseline_7d_ms: 55.0,
          hrv_baseline_30d_ms: null,
          resting_hr_bpm: 51,
          sleep_duration_min: 430,
          stress_avg: 26,
        },
        {
          date: '2026-12-10',
          readiness_score: 68,
          status: 'balanced',
          ctl: 24.1,
          atl: 31.0,
          tsb: -6.9,
          acwr: 1.29,
          daily_load: 42.0,
          hrv_ms: 56.0,
          hrv_baseline_7d_ms: 55.2,
          hrv_baseline_30d_ms: null,
          resting_hr_bpm: 51,
          sleep_duration_min: 440,
          stress_avg: 28,
        },
      ],
    });

    const api = createBackendReadinessApi(client);
    const overview = await api.getOverview('2026-12-10');
    const trends = await api.getTrends(30);

    expect(overview.training_load.acwr).toBeNull();
    expect(overview.training_load.acwr_zone).toBeNull();
    expect(trends.points[0]?.acwr).toBeNull();
    expect(trends.points[1]?.acwr).toBe(1.29);
  });

  it('validates life-event create payload before posting and supports update/delete', async () => {
    const { client, post, patch, del } = createStubClient();
    post.mockResolvedValue({
      event: {
        event_id: 'evt-010',
        kind: 'travel',
        title: 'Flight to Boulder',
        start_date: '2026-12-30',
        end_date: '2026-12-31',
        severity: 'moderate',
        notes: 'Early departure',
        created_at: '2026-12-31T08:00:00Z',
        updated_at: '2026-12-31T08:00:00Z',
      },
      readiness_score: 52,
      proposal_id: 'prop-001',
    });
    patch.mockResolvedValue({
      event_id: 'evt-010',
      kind: 'travel',
      title: 'Updated Flight',
      start_date: '2026-12-30',
      end_date: '2026-12-31',
      severity: 'high',
      notes: 'Delayed',
      created_at: '2026-12-31T08:00:00Z',
      updated_at: '2026-12-31T09:00:00Z',
    });

    const api = createBackendReadinessApi(client);

    await expect(
      api.createLifeEvent({
        kind: 'travel',
        title: '',
        start_date: '2026-12-30',
        severity: 'moderate',
      }),
    ).rejects.toThrow(/Title is required/);
    expect(post).not.toHaveBeenCalled();

    const created = await api.createLifeEvent({
      kind: 'travel',
      title: 'Flight to Boulder',
      start_date: '2026-12-30',
      end_date: '2026-12-31',
      severity: 'moderate',
      notes: 'Early departure',
      evaluate_proposals: true,
    });
    expect(created.event.event_id).toBe('evt-010');
    expect(post).toHaveBeenCalledWith(
      '/api/v1/readiness/life-events',
      expect.objectContaining({ title: 'Flight to Boulder' }),
    );

    const updated = await api.updateLifeEvent('evt-010', {
      title: 'Updated Flight',
      severity: 'high',
    });
    expect(updated.severity).toBe('high');
    expect(patch).toHaveBeenCalledWith('/api/v1/readiness/life-events/evt-010', {
      title: 'Updated Flight',
      severity: 'high',
    });

    await api.deleteLifeEvent('evt-010');
    expect(del).toHaveBeenCalledWith('/api/v1/readiness/life-events/evt-010');
  });

  it('fetches and validates deterministic comparisons via Zod and rejects malformed payloads', async () => {
    const { buildMockComparisonsResponse } = await import('./mockComparisons');
    const sample = buildMockComparisonsResponse({ as_of_date: '2027-01-02', years: 3 });
    const { client, get } = createStubClient();
    get.mockResolvedValueOnce(sample).mockResolvedValueOnce({ as_of_date: '2027-01-02', years: 9 });

    const api = createBackendReadinessApi(client);
    const parsed = await api.getComparisons({
      as_of_date: '2027-01-02',
      years: 3,
      sport: 'running',
    });
    expect(parsed.years).toBe(3);
    expect(get).toHaveBeenCalledWith('/api/v1/telemetry/comparisons', {
      query: { as_of_date: '2027-01-02', years: 3, sport: 'running' },
    });

    await expect(api.getComparisons({ years: 5 })).rejects.toThrow();
  });
});
