import { describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import { PLANS_API_KEY } from '../api';
import type { PlansApi } from '../api';
import { createMockPlansApi } from '../api/mock';
import { usePlansStore } from './plans.store';

const DummyRoot = { template: '<div />' };

function setupStoreWithApi(api: PlansApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const app = createApp(DummyRoot);
  app.use(pinia);
  app.provide(PLANS_API_KEY, api);
  const store = app.runWithContext(() => usePlansStore());
  return { store, app };
}

describe('usePlansStore', () => {
  it('throws a clear error when PLANS_API_KEY is not provided', () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp(DummyRoot);
    app.use(pinia);

    expect(() => app.runWithContext(() => usePlansStore())).toThrow(/PLANS_API_KEY not provided/);
  });

  it('loads parallel plans, unified schedule, and multi-sport benchmarks', async () => {
    const mockApi = createMockPlansApi();
    const { store } = setupStoreWithApi(mockApi);

    await store.fetchAll();

    expect(store.loading).toBe(false);
    expect(store.error).toBeNull();
    expect(store.plans).toHaveLength(2);
    expect(store.primaryPlan?.title).toBe('Sub-1:45 Half Marathon');
    expect(store.supportingPlans).toHaveLength(1);
    expect(store.supportingPlans[0]?.title).toBe('Zone 2 Aerobic Base & Strength');
    expect(store.schedule?.days).toHaveLength(7);
    expect(store.conflictDaysCount).toBeGreaterThanOrEqual(1);
    expect(store.telemetryBenchmarks?.running?.vdot).toBe(48.6);
    expect(store.getBenchmarksForPlan('plan-hm-2027')?.on_track).toBe(true);
  });

  it('creates a new plan and refreshes unified schedule', async () => {
    const mockApi = createMockPlansApi();
    const { store } = setupStoreWithApi(mockApi);
    await store.fetchAll();

    const created = await store.createPlan({
      title: 'Boulder 70.3 Prep',
      kind: 'date_bound',
      priority: 'supporting',
      sports: ['triathlon', 'swimming'],
      start_date: '2027-01-01',
      target_date: '2027-06-12',
      weekly_target_hours: 8.5,
      weekly_target_load: 410,
      notes: 'Build swim CSS alongside primary HM block.',
    });

    expect(created.plan_id).toContain('plan-custom-');
    expect(store.plans).toHaveLength(3);
    expect(store.primaryPlan?.plan_id).toBe('plan-hm-2027');
  });

  it('promotes supporting plan to primary and demotes previous primary', async () => {
    const mockApi = createMockPlansApi();
    const { store } = setupStoreWithApi(mockApi);
    await store.fetchAll();

    await store.setPlanPriority('plan-z2-strength', 'primary');

    expect(store.primaryPlan?.plan_id).toBe('plan-z2-strength');
    const previousPrimary = store.plans.find((p) => p.plan_id === 'plan-hm-2027');
    expect(previousPrimary?.priority).toBe('supporting');
  });

  it('pauses, resumes, and deletes a plan cleanly', async () => {
    const mockApi = createMockPlansApi();
    const { store } = setupStoreWithApi(mockApi);
    await store.fetchAll();

    const supporting = store.supportingPlans[0];
    expect(supporting).toBeDefined();
    if (!supporting) return;

    await store.togglePausePlan(supporting);
    expect(store.pausedPlans).toHaveLength(1);
    expect(store.activePlans).toHaveLength(1);

    const paused = store.pausedPlans[0];
    expect(paused).toBeDefined();
    if (!paused) return;

    await store.togglePausePlan(paused);
    expect(store.activePlans).toHaveLength(2);

    await store.deletePlan(supporting.plan_id);
    expect(store.plans).toHaveLength(1);
  });

  it('captures API problem errors without throwing uncaught exceptions on fetchAll', async () => {
    const mockApi = createMockPlansApi();
    vi.spyOn(mockApi, 'listPlans').mockRejectedValue(
      new ApiProblemError({
        status: 503,
        problemType: 'urn:switchback:problem:service-unavailable',
        title: 'Service Unavailable',
        detail: 'Storage temporarily unavailable.',
        instance: '/api/v1/plans',
        correlationId: 'corr-503',
      }),
    );

    const { store } = setupStoreWithApi(mockApi);
    await store.fetchAll();

    expect(store.loading).toBe(false);
    expect(store.error).toBe('Storage temporarily unavailable.');
  });
});
