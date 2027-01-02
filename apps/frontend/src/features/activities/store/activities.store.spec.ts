import { describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import { ACTIVITIES_API_KEY } from '../api';
import type { ActivitiesApi } from '../api';
import { createMockActivitiesApi } from '../api/mock';
import { useActivitiesStore } from './activities.store';

const DummyRoot = { template: '<div />' };

function setupStoreWithApi(api: ActivitiesApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const app = createApp(DummyRoot);
  app.use(pinia);
  app.provide(ACTIVITIES_API_KEY, api);
  const store = app.runWithContext(() => useActivitiesStore());
  return { store, app };
}

describe('useActivitiesStore', () => {
  it('throws a clear error when ACTIVITIES_API_KEY is not provided', () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp(DummyRoot);
    app.use(pinia);

    expect(() => app.runWithContext(() => useActivitiesStore())).toThrow(
      /ACTIVITIES_API_KEY not provided/,
    );
  });

  it('fetches multi-sport activities, filters by sport/query, and sorts client-side', async () => {
    const api = createMockActivitiesApi();
    const { store } = setupStoreWithApi(api);

    await store.fetchActivities(true);
    expect(store.items.length).toBeGreaterThanOrEqual(8);
    expect(store.loadingList).toBe(false);

    await store.setFilters({ sport: 'cycling' });
    expect(store.items.length).toBeGreaterThanOrEqual(2);
    expect(store.items.every((a) => a.sport === 'cycling')).toBe(true);
    expect(store.hasActiveFilters).toBe(true);

    store.setSort('training_load');
    const loads = store.sortedItems.map((a) => a.training_load ?? -1);
    expect(loads).toEqual(loads.toSorted((a, b) => b - a));

    await store.clearFilters();
    expect(store.hasActiveFilters).toBe(false);
    expect(store.items.some((a) => a.sport === 'swimming')).toBe(true);
    expect(store.items.some((a) => a.sport === 'strength')).toBe(true);
  });

  it('fetches detail and telemetry streams when has_streams is true, and skips when false', async () => {
    const api = createMockActivitiesApi();
    const streamsSpy = vi.spyOn(api, 'getActivityStreams');
    const { store } = setupStoreWithApi(api);

    await store.fetchActivityDetail('17823400123');
    expect(store.currentDetail?.activity_id).toBe('17823400123');
    expect(store.currentStreams?.sample_count).toBeGreaterThan(0);
    expect(streamsSpy).toHaveBeenCalledTimes(1);

    streamsSpy.mockClear();
    await store.fetchActivityDetail('17823400110');
    expect(store.currentDetail?.sport).toBe('strength');
    expect(store.currentStreams).toBeNull();
    expect(streamsSpy).not.toHaveBeenCalled();
  });

  it('sets detailNotFound on 404 ApiProblemError', async () => {
    const api = createMockActivitiesApi();
    const { store } = setupStoreWithApi(api);

    await store.fetchActivityDetail('does-not-exist');
    expect(store.detailNotFound).toBe(true);
    expect(store.currentDetail).toBeNull();
  });

  it('uploads FIT file and prepends created summary to feed', async () => {
    const api = createMockActivitiesApi();
    const { store } = setupStoreWithApi(api);
    await store.fetchActivities(true);
    const initialTotal = store.totalCount ?? 0;

    const file = new File([new Uint8Array([1, 2, 3])], 'alpine-climb.fit');
    const created = await store.uploadFitFile({ file, name: 'Alpine Climb Test' });

    expect(created.name).toBe('Alpine Climb Test');
    expect(store.items[0]?.activity_id).toBe(created.activity_id);
    expect(store.totalCount).toBe(initialTotal + 1);
  });

  it('captures uploadError when upload fails', async () => {
    const api = createMockActivitiesApi();
    vi.spyOn(api, 'uploadFit').mockRejectedValue(
      new ApiProblemError({
        status: 400,
        problemType: 'urn:switchback:problem:bad-request',
        title: 'Bad Request',
        detail: 'Corrupt FIT header',
        instance: '/api/v1/telemetry/activities/upload-fit',
        correlationId: 'corr-fit-400',
      }),
    );
    const { store } = setupStoreWithApi(api);
    const file = new File([new Uint8Array([1, 2, 3])], 'corrupt.fit');

    await expect(store.uploadFitFile({ file })).rejects.toBeInstanceOf(ApiProblemError);
    expect(store.uploadError).toBe('Corrupt FIT header');
  });

  it('auto-fetches summary-only activity FIT once, hydrates in place, and deduplicates 404/429', async () => {
    const api = createMockActivitiesApi();
    const parseSpy = vi.spyOn(api, 'parseActivityFit');
    const streamsSpy = vi.spyOn(api, 'getActivityStreams');
    const { store } = setupStoreWithApi(api);

    // Summary-only running activity hydrates via parseActivityFit -> getActivityStreams
    await store.fetchActivityDetail('17823400075');
    expect(parseSpy).toHaveBeenCalledWith('17823400075');
    expect(store.currentDetail?.fit_parsed).toBe(true);
    expect(store.currentStreams?.sample_count).toBeGreaterThan(0);
    expect(store.fitFetchState).toBe('idle');
    expect(streamsSpy).toHaveBeenCalledWith('17823400075', { downsample_max_points: 500 });

    // Strength no-archive returns 404 -> cached unavailable outcome without re-fetching on revisit
    parseSpy.mockClear();
    await store.fetchActivityDetail('17823400110');
    expect(parseSpy).toHaveBeenCalledTimes(1);
    expect(store.fitFetchState).toBe('unavailable');

    await store.fetchActivityDetail('17823400110');
    expect(parseSpy).toHaveBeenCalledTimes(1);
    expect(store.fitFetchState).toBe('unavailable');

    // Rate limit 429 records retryAfterSecs and skips repeat auto-fetch on revisit
    const rlApi = createMockActivitiesApi();
    const rlSpy = vi.spyOn(rlApi, 'parseActivityFit').mockRejectedValueOnce(
      new ApiProblemError({
        status: 429,
        problemType: 'urn:switchback:problem:rate-limited',
        title: 'Too Many Requests',
        detail: 'Provider rate limit active.',
        instance: '/api/v1/telemetry/activities/17823400075/parse-fit',
        correlationId: 'corr-rl-429',
        retryAfterSecs: 45,
      }),
    );
    const { store: rlStore } = setupStoreWithApi(rlApi);
    await rlStore.fetchActivityDetail('17823400075');
    expect(rlStore.fitFetchState).toBe('rate_limited');
    expect(rlStore.fitRetryAfterSecs).toBe(45);

    await rlStore.fetchActivityDetail('17823400075');
    expect(rlSpy).toHaveBeenCalledTimes(1);
    expect(rlStore.fitFetchState).toBe('rate_limited');

    // Explicit manual retry bypasses attemptedAutoFetchIds
    await rlStore.parseCurrentFit();
    expect(rlSpy).toHaveBeenCalledTimes(2);
    expect(rlStore.fitFetchState).toBe('idle');
    expect(rlStore.currentDetail?.fit_parsed).toBe(true);
  });
});
