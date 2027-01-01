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
});
