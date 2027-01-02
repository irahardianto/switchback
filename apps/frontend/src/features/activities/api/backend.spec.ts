import { describe, expect, it, vi } from 'vitest';
import type { ApiClient, RequestOptions } from '@/lib/apiClient';
import { MAX_FIT_UPLOAD_BYTES } from '../types';
import { createBackendActivitiesApi } from './backend';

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

  return { client, get, post, postForm };
}

const sampleDetail = {
  activity_id: 'act-1',
  source: 'fit_upload',
  sport: 'running',
  sub_sport: 'trail_running',
  name: 'Mesa Threshold',
  start_time: '2026-12-29T13:30:00Z',
  local_date: '2026-12-29',
  duration_sec: 3120,
  moving_time_sec: 3085,
  distance_m: 10420,
  elevation_gain_m: 142,
  avg_hr_bpm: 158,
  max_hr_bpm: 177,
  avg_power_watts: 312,
  normalized_power_watts: null,
  avg_pace_sec_per_km: 299.4,
  avg_cadence: 176,
  calories: 684,
  training_load: 68.5,
  training_load_method: 'hr_trimp',
  strength_volume_kg: null,
  matched_plan_id: 'plan-hm-2027',
  matched_session_id: 'sess-042',
  has_streams: true,
  description: null,
  laps: [],
  hr_zone_seconds: [120, 940, 820, 1080, 160],
  power_zone_seconds: null,
  aerobic_te: 3.4,
  anaerobic_te: 1.2,
  raw_fit_available: true,
  updated_at: '2026-12-29T15:00:00Z',
};

describe('createBackendActivitiesApi', () => {
  it('queries activities with snake_case params and parses response via Zod', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({
      items: [sampleDetail],
      next_cursor: null,
      has_more: false,
      total_count: 1,
    });
    const api = createBackendActivitiesApi(client);

    const res = await api.listActivities({
      sport: 'running',
      q: '  Mesa ',
      limit: 20,
    });

    expect(res.items).toHaveLength(1);
    expect(res.items[0]?.activity_id).toBe('act-1');
    expect(get).toHaveBeenCalledWith('/api/v1/telemetry/activities', {
      query: {
        sport: 'running',
        q: 'Mesa',
        limit: 20,
      },
    });
  });

  it('rejects malformed activity stream responses at boundary', async () => {
    const { client, get } = createStubClient();
    get.mockResolvedValue({ activity_id: 'act-1', sample_count: 'invalid' });
    const api = createBackendActivitiesApi(client);

    await expect(api.getActivityStreams('act-1')).rejects.toThrow();
  });

  it('rejects unsupported file extensions and oversized FIT files before network upload', async () => {
    const { client, postForm } = createStubClient();
    const api = createBackendActivitiesApi(client);

    const badExt = new File(['hello'], 'workout.csv', { type: 'text/csv' });
    await expect(api.uploadFit({ file: badExt })).rejects.toThrow(/Unsupported file type/i);

    const oversized = new File([new Uint8Array(100)], 'huge.fit');
    Object.defineProperty(oversized, 'size', { value: MAX_FIT_UPLOAD_BYTES + 1 });
    await expect(api.uploadFit({ file: oversized })).rejects.toThrow(/10 MiB/i);
    expect(postForm).not.toHaveBeenCalled();
  });

  it('uploads valid FIT multipart form data and parses detail response', async () => {
    const { client, postForm } = createStubClient();
    postForm.mockResolvedValue(sampleDetail);
    const api = createBackendActivitiesApi(client);

    const fitFile = new File([new Uint8Array([1, 2, 3, 4])], 'mesa.fit');
    const created = await api.uploadFit({ file: fitFile, name: '  Mesa Threshold  ' });

    expect(created.activity_id).toBe('act-1');
    expect(postForm).toHaveBeenCalledTimes(1);
    const [path, formData] = postForm.mock.calls[0] ?? [];
    expect(path).toBe('/api/v1/telemetry/activities/upload-fit');
    expect(formData).toBeInstanceOf(FormData);
    expect((formData as FormData).get('name')).toBe('Mesa Threshold');
  });

  it('posts empty body to parse-fit endpoint and parses fit_parsed response', async () => {
    const { client, post } = createStubClient();
    post.mockResolvedValue({ ...sampleDetail, fit_parsed: true });
    const api = createBackendActivitiesApi(client);

    const parsed = await api.parseActivityFit('act/123');

    expect(parsed.fit_parsed).toBe(true);
    expect(post).toHaveBeenCalledWith(
      '/api/v1/telemetry/activities/act%2F123/parse-fit',
      undefined,
    );
  });
});
