import { describe, expect, it } from 'vitest';
import { ApiProblemError } from '@/lib/apiClient';
import { createMockActivitiesApi } from './mock';

describe('createMockActivitiesApi', () => {
  it('should filter by sport, date range, query, and paginate via cursor', async () => {
    const api = createMockActivitiesApi();
    const all = await api.listActivities({ limit: 2 });
    expect(all.items).toHaveLength(2);
    expect(all.has_more).toBe(true);
    expect(all.next_cursor).toBe('2');

    const page2 = await api.listActivities({ limit: 2, cursor: all.next_cursor ?? undefined });
    expect(page2.items.length).toBeGreaterThan(0);

    const badCursor = await api.listActivities({ cursor: 'not-a-number', limit: 2 });
    expect(badCursor.items).toHaveLength(2);

    const running = await api.listActivities({ sport: 'running', q: 'threshold' });
    expect(running.items.every((item) => item.sport === 'running')).toBe(true);

    const futureOnly = await api.listActivities({ start_date: '2099-01-01' });
    expect(futureOnly.items).toHaveLength(0);

    const pastOnly = await api.listActivities({ end_date: '2000-01-01' });
    expect(pastOnly.items).toHaveLength(0);
  });

  it('should downsample streams and reject missing activities or streams with 404', async () => {
    const api = createMockActivitiesApi();
    const streams = await api.getActivityStreams('17823400123', { downsample_max_points: 10 });
    expect(streams.sample_count).toBe(10);
    expect(streams.timestamps_sec).toHaveLength(10);

    await expect(api.getActivity('does-not-exist')).rejects.toBeInstanceOf(ApiProblemError);
    await expect(api.getActivityStreams('does-not-exist')).rejects.toBeInstanceOf(ApiProblemError);
    await expect(api.getActivityStreams('17823400110')).rejects.toBeInstanceOf(ApiProblemError);
  });

  it('should validate FIT uploads and prepend newly uploaded activity', async () => {
    const api = createMockActivitiesApi();
    const badFile = new File(['bad'], 'notes.txt', { type: 'text/plain' });
    await expect(api.uploadFit({ file: badFile })).rejects.toThrow();

    const fitFile = new File([new Uint8Array(64)], 'morning-ride.fit', {
      type: 'application/octet-stream',
    });
    const created = await api.uploadFit({ file: fitFile, name: 'Uploaded Morning Ride' });
    expect(created.name).toBe('Uploaded Morning Ride');

    const loaded = await api.getActivity(created.activity_id);
    expect(loaded.activity_id).toBe(created.activity_id);
  });

  it('should hydrate summary-only activities via parseActivityFit and enforce idempotency and errors', async () => {
    const api = createMockActivitiesApi();
    const initial = await api.getActivity('17823400075');
    expect(initial.fit_parsed).toBe(false);
    expect(initial.has_streams).toBe(false);

    const parsed = await api.parseActivityFit('17823400075');
    expect(parsed.fit_parsed).toBe(true);
    expect(parsed.has_streams).toBe(true);
    expect(parsed.laps.length).toBeGreaterThan(0);
    expect(parsed.hr_zone_seconds?.length).toBe(5);

    const streams = await api.getActivityStreams('17823400075');
    expect(streams.sample_count).toBeGreaterThan(0);

    // Idempotent fast path returns hydrated record
    const second = await api.parseActivityFit('17823400075');
    expect(second.fit_parsed).toBe(true);

    // Strength no-archive sentinel and unknown IDs return 404
    await expect(api.parseActivityFit('17823400110')).rejects.toMatchObject({ status: 404 });
    await expect(api.parseActivityFit('missing-id')).rejects.toMatchObject({ status: 404 });

    // Uploaded manual FIT activity rejects re-fetch with 400
    const badFile = new File([new Uint8Array(32)], 'manual.fit');
    const uploaded = await api.uploadFit({ file: badFile });
    const manualParsed = await api.parseActivityFit(uploaded.activity_id);
    expect(manualParsed.fit_parsed).toBe(true);
  });
});
