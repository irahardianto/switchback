import { describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import { READINESS_API_KEY } from '../api';
import type { ReadinessApi } from '../api';
import { createMockReadinessApi } from '../api/mock';
import { useReadinessStore } from './readiness.store';

const DummyRoot = { template: '<div />' };

function setupStore(api: ReadinessApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const app = createApp(DummyRoot);
  app.use(pinia);
  app.provide(READINESS_API_KEY, api);
  const store = app.runWithContext(() => useReadinessStore());
  return { store, app };
}

describe('useReadinessStore', () => {
  it('throws a clear error when READINESS_API_KEY is not provided', () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp(DummyRoot);
    app.use(pinia);

    expect(() => app.runWithContext(() => useReadinessStore())).toThrow(
      /READINESS_API_KEY not provided/,
    );
  });

  it('loads multi-week overview, trends, wellness, and life events', async () => {
    const mockApi = createMockReadinessApi();
    const { store } = setupStore(mockApi);

    await store.loadAll(30);

    expect(store.overview?.score).toBe(52);
    expect(store.overview?.status).toBe('caution');
    expect(store.overview?.training_load.acwr).toBe(1.42);
    expect(store.trendPoints).toHaveLength(30);
    expect(store.wellnessItems).toHaveLength(30);
    expect(store.hrvSeries[store.hrvSeries.length - 1]).toBe(47.2);
    expect(store.rhrSeries[store.rhrSeries.length - 1]).toBe(55);
    expect(store.lifeEvents.length).toBeGreaterThanOrEqual(2);
  });

  it('switches trend window cleanly between 7d, 30d, and 90d', async () => {
    const mockApi = createMockReadinessApi();
    const { store } = setupStore(mockApi);

    await store.loadAll(30);
    expect(store.trendPoints).toHaveLength(30);

    await store.setWindowDays(90);
    expect(store.selectedDays).toBe(90);
    expect(store.trendPoints).toHaveLength(90);

    await store.setWindowDays(7);
    expect(store.selectedDays).toBe(7);
    expect(store.trendPoints).toHaveLength(7);
  });

  it('creates, updates, and deletes life events while refreshing overview', async () => {
    const mockApi = createMockReadinessApi();
    const { store } = setupStore(mockApi);
    await store.loadAll(30);
    const initialCount = store.lifeEvents.length;

    const created = await store.createLifeEvent({
      kind: 'late_night',
      title: 'Delayed train home',
      start_date: '2026-12-31',
      severity: 'moderate',
      notes: 'Got in at 01:30',
      evaluate_proposals: true,
    });
    expect(store.lifeEvents).toHaveLength(initialCount + 1);
    expect(
      store.overview?.active_life_events.some((e) => e.event_id === created.event.event_id),
    ).toBe(true);

    const updated = await store.updateLifeEvent(created.event.event_id, {
      severity: 'high',
      title: 'Very late train home',
    });
    expect(updated.severity).toBe('high');
    expect(store.lifeEvents.find((e) => e.event_id === created.event.event_id)?.title).toBe(
      'Very late train home',
    );

    await store.deleteLifeEvent(created.event.event_id);
    expect(store.lifeEvents).toHaveLength(initialCount);
  });

  it('isolates section error when trends fail without breaking overview', async () => {
    const mockApi = createMockReadinessApi();
    vi.spyOn(mockApi, 'getTrends').mockRejectedValue(
      new ApiProblemError({
        status: 502,
        problemType: 'urn:switchback:problem:bad-gateway',
        title: 'Upstream Error',
        detail: 'Telemetry store unreachable.',
        instance: '/api/v1/readiness/trends',
        correlationId: 'corr-502',
      }),
    );

    const { store } = setupStore(mockApi);
    await store.loadAll(30);

    expect(store.overview?.score).toBe(52);
    expect(store.errorOverview).toBeNull();
    expect(store.errorTrends).toBe('Telemetry store unreachable.');
  });

  it('exposes status tone, labels, computed wellness series, and skips redundant window reload', async () => {
    const { readinessStatusLabel, readinessStatusToTone } = await import('./readiness.store');
    expect(readinessStatusToTone('balanced')).toBe('ready');
    expect(readinessStatusToTone('caution')).toBe('caution');
    expect(readinessStatusToTone('overreaching')).toBe('rest');
    expect(readinessStatusToTone('insufficient_data')).toBe('neutral');
    expect(readinessStatusLabel('balanced')).toBe('Ready');
    expect(readinessStatusLabel('caution')).toBe('Caution');
    expect(readinessStatusLabel('overreaching')).toBe('Rest');
    expect(readinessStatusLabel('insufficient_data')).toBe('Insufficient Data');

    const mockApi = createMockReadinessApi();
    const trendsSpy = vi.spyOn(mockApi, 'getTrends');
    const { store } = setupStore(mockApi);

    expect(store.statusTone).toBe('neutral');
    expect(store.latestWellness).toBeNull();
    expect(store.isLoading).toBe(false);

    await store.loadAll(30);
    expect(store.statusTone).toBe('caution');
    expect(store.latestWellness).not.toBeNull();
    expect(store.sleepMinutesSeries.length).toBeGreaterThan(0);
    expect(store.bodyBatterySeries.length).toBeGreaterThan(0);
    expect(store.stressSeries.length).toBeGreaterThan(0);
    expect(store.spo2Series.length).toBeGreaterThan(0);

    const callsBefore = trendsSpy.mock.calls.length;
    await store.setWindowDays(30);
    expect(trendsSpy).toHaveBeenCalledTimes(callsBefore);
  });

  it('surfaces errors across overview, wellness, life events, and life-event mutations', async () => {
    const mockApi = createMockReadinessApi();
    vi.spyOn(mockApi, 'getOverview').mockRejectedValueOnce(new Error('Overview down'));
    vi.spyOn(mockApi, 'getWellness').mockRejectedValueOnce('raw string failure');
    vi.spyOn(mockApi, 'listLifeEvents').mockRejectedValueOnce(new Error('Events down'));
    vi.spyOn(mockApi, 'createLifeEvent').mockRejectedValueOnce(new Error('Create failed'));
    vi.spyOn(mockApi, 'updateLifeEvent').mockRejectedValueOnce(new Error('Update failed'));
    vi.spyOn(mockApi, 'deleteLifeEvent').mockRejectedValueOnce(new Error('Delete failed'));

    const { store } = setupStore(mockApi);
    await store.loadOverview();
    expect(store.errorOverview).toBe('Overview down');

    await store.loadWellness(7);
    expect(store.errorWellness).toBe('Unable to load wellness history.');

    await store.loadLifeEvents();
    expect(store.errorLifeEvents).toBe('Events down');

    await expect(
      store.createLifeEvent({
        kind: 'illness',
        title: 'Cold',
        start_date: '2026-12-30',
        severity: 'low',
        evaluate_proposals: false,
      }),
    ).rejects.toThrow('Create failed');
    expect(store.errorLifeEvents).toBe('Create failed');

    await expect(store.updateLifeEvent('evt-1', { title: 'Updated' })).rejects.toThrow(
      'Update failed',
    );
    expect(store.errorLifeEvents).toBe('Update failed');

    await expect(store.deleteLifeEvent('evt-1')).rejects.toThrow('Delete failed');
    expect(store.errorLifeEvents).toBe('Delete failed');
  });

  it('loads comparisons, steps reference month, switches year span with dedup, and handles error', async () => {
    const mockApi = createMockReadinessApi();
    const cmpSpy = vi.spyOn(mockApi, 'getComparisons');
    const { store } = setupStore(mockApi);

    const loaded = await store.loadComparisons();
    expect(loaded?.years).toBe(5);
    expect(store.comparisonsAsOfDate).toBe('2026-12-31');
    expect(store.comparisons?.ytd.series).toHaveLength(5);

    // Same year span skips redundant fetch
    cmpSpy.mockClear();
    await store.setComparisonsYears(5);
    expect(cmpSpy).not.toHaveBeenCalled();

    // Changing span triggers fetch
    await store.setComparisonsYears(3);
    expect(store.comparisons?.years).toBe(3);
    expect(cmpSpy).toHaveBeenCalledWith({ years: 3, as_of_date: '2026-12-31' });

    // Stepping month updates as_of_date
    await store.setComparisonsAsOfDate('2026-11-30');
    expect(store.comparisonsAsOfDate).toBe('2026-11-30');
    expect(store.comparisons?.as_of_date).toBe('2026-11-30');

    // Error handling isolates errorComparisons
    cmpSpy.mockRejectedValueOnce(new Error('Comparisons unavailable'));
    const failed = await store.loadComparisons();
    expect(failed).toBeNull();
    expect(store.errorComparisons).toBe('Comparisons unavailable');
  });
});
