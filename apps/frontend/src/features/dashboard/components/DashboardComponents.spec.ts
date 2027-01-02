import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { MetricToggles } from '@/features/auth';
import { createMockDashboardApi } from '../api/mock';
import SyncNowControl from './SyncNowControl.vue';
import ProactiveProposalBanner from './ProactiveProposalBanner.vue';
import UnifiedScheduleCard from './UnifiedScheduleCard.vue';
import ParallelPlanProgressCard from './ParallelPlanProgressCard.vue';
import TelemetryMetricsGrid from './TelemetryMetricsGrid.vue';
import RecentActivitiesCard from './RecentActivitiesCard.vue';

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/plans', component: { template: '<div />' } },
      { path: '/proposals', component: { template: '<div />' } },
      { path: '/activities', component: { template: '<div />' } },
      { path: '/activities/:id', component: { template: '<div />' } },
    ],
  });
}

describe('Dashboard components', () => {
  it('renders SyncNowControl and displays rate-limit cooldown state', async () => {
    const api = createMockDashboardApi();
    const syncStatus = await api.getSyncStatus();
    const router = createTestRouter();

    const wrapper = mount(SyncNowControl, {
      props: { syncStatus, cooldownSecs: 45, error: 'Sync rate limit reached. Try again in 45s.' },
      global: { plugins: [router] },
    });

    const btn = wrapper.get('button');
    expect(btn.attributes('disabled')).toBeDefined();
    expect(btn.text()).toContain('Wait 45s');
    expect(wrapper.text()).toContain('Sync rate limit reached');

    const activeWrapper = mount(SyncNowControl, {
      props: { syncStatus },
      global: { plugins: [router] },
    });
    await activeWrapper.get('button').trigger('click');
    expect(activeWrapper.emitted('sync')).toHaveLength(1);

    const pausedBackfill = {
      horizon_days: 1095 as const,
      status: 'paused' as const,
      backfill_target_date: '2024-01-01',
      backfill_cursor_date: '2025-04-30',
      background_assist: true,
      chunks_completed: 6,
      chunks_total: 18,
      activities_imported: 412,
      wellness_days_imported: 780,
      earliest_synced_date: '2025-05-01',
      updated_at: '2027-01-02T00:00:00Z',
    };
    const pausedWrapper = mount(SyncNowControl, {
      props: { syncStatus, backfill: pausedBackfill },
      global: { plugins: [router] },
    });
    expect(pausedWrapper.text()).toContain('Import paused (6/18)');
    expect(pausedWrapper.find('a[href="/settings#data-sync"]').exists()).toBe(true);

    const runningWrapper = mount(SyncNowControl, {
      props: { syncStatus, backfill: { ...pausedBackfill, status: 'in_progress' } },
      global: { plugins: [router] },
    });
    expect(runningWrapper.text()).toContain('Syncing history (6/18)');

    const compactWrapper = mount(SyncNowControl, {
      props: { syncStatus, backfill: pausedBackfill, compact: true },
      global: { plugins: [router] },
    });
    expect(compactWrapper.find('.sb-sync-backfill-pill').exists()).toBe(false);
  });

  it('renders ProactiveProposalBanner diff and emits accept, dismiss, and discuss hooks', async () => {
    const api = createMockDashboardApi();
    const proposalsRes = await api.listPendingProposals();
    const proposal = proposalsRes.items[0] ?? null;
    const router = createTestRouter();

    const wrapper = mount(ProactiveProposalBanner, {
      props: { proposal },
      global: { plugins: [router] },
    });

    expect(wrapper.text()).toContain("Swap today's threshold run for Easy Zone 2");
    expect(wrapper.text()).toContain('Threshold Intervals 3x10m');
    expect(wrapper.text()).toContain('Easy Aerobic Zone 2');

    const buttons = wrapper.findAll('button');
    await buttons.find((b) => b.text().includes('Accept Adaptation'))?.trigger('click');
    await buttons.find((b) => b.text().includes('Dismiss'))?.trigger('click');
    await buttons.find((b) => b.text().includes('Discuss with Coach'))?.trigger('click');

    expect(wrapper.emitted('accept')).toEqual([['prop-001']]);
    expect(wrapper.emitted('dismiss')).toEqual([['prop-001']]);
    expect(wrapper.emitted('discuss')).toEqual([['prop-001']]);

    const clearWrapper = mount(ProactiveProposalBanner, {
      props: { proposal: null, primaryAdherencePct: 88 },
      global: { plugins: [router] },
    });
    expect(clearWrapper.text()).toContain('All Clear');
    expect(clearWrapper.text()).toContain('88%');
  });

  it('renders UnifiedScheduleCard linking Primary & Supporting sessions and conflict banner', async () => {
    const api = createMockDashboardApi();
    const schedule = await api.getSchedule();
    const router = createTestRouter();

    const wrapper = mount(UnifiedScheduleCard, {
      props: {
        day: schedule.days[0] ?? null,
        weeklyBudgetLoad: schedule.weekly_budget_load,
        weeklyPlannedLoad: schedule.weekly_planned_load,
      },
      global: { plugins: [router] },
    });

    expect(wrapper.text()).toContain('Primary');
    expect(wrapper.text()).toContain('Supporting');
    expect(wrapper.text()).toContain('Threshold Intervals 3x10m');
    expect(wrapper.text()).toContain('Single-Leg Strength & Hip Mobility');
    expect(wrapper.text()).toContain('Two hard sessions stacked');

    const baseDay = schedule.days[0];
    if (!baseDay) throw new Error('Expected seeded day');
    const overloadWrapper = mount(UnifiedScheduleCard, {
      props: {
        day: { ...baseDay, planned_load: 110, daily_budget_load: 27 },
      },
      global: { plugins: [router] },
    });
    expect(overloadWrapper.text()).toContain('(407%)');
    expect(overloadWrapper.get('.sb-schedule-budget__fill').attributes('style')).toContain(
      'width: 100%',
    );
  });

  it('renders ParallelPlanProgressCard with Primary plan first and benchmark projection', async () => {
    const api = createMockDashboardApi();
    const [plansRes, benchmarks] = await Promise.all([
      api.listActivePlans(),
      api.getPlanBenchmarks('plan-hm-2027'),
    ]);
    const router = createTestRouter();

    const wrapper = mount(ParallelPlanProgressCard, {
      props: {
        plans: plansRes.items,
        primaryBenchmarks: benchmarks,
        anchorDate: '2026-12-31',
      },
      global: { plugins: [router] },
    });

    const titles = wrapper.findAll('.sb-plan-row__title').map((el) => el.text());
    expect(titles[0]).toBe('Spring Half Marathon — Sub 1:45');
    expect(wrapper.text()).toContain('Half Marathon 1:35:40');
    expect(wrapper.text()).toContain('108d left');
  });

  it('respects user MetricToggles in TelemetryMetricsGrid', async () => {
    const api = createMockDashboardApi();
    const [readiness, trends, wellness] = await Promise.all([
      api.getReadinessOverview(),
      api.getReadinessTrends(30),
      api.getWellness(),
    ]);

    const toggles: MetricToggles = {
      sleep: true,
      hrv: true,
      resting_hr: false,
      body_battery: false,
      stress: false,
      spo2: false,
      vo2_max: false,
      hr_zones: true,
      weight: true,
      strength_load: true,
      steps: true,
      hydration: false,
    };

    const wrapper = mount(TelemetryMetricsGrid, {
      props: {
        readiness,
        trendPoints: trends.points,
        wellnessItems: wellness.items,
        metricToggles: toggles,
        units: 'metric',
      },
    });

    expect(wrapper.text()).toContain('HRV (7d vs 30d)');
    expect(wrapper.text()).toContain('Sleep Debt');
    expect(wrapper.text()).toContain('ACWR Load Ratio');
    expect(wrapper.text()).toContain('Weight');
    expect(wrapper.text()).toContain('Daily Steps');
    expect(wrapper.text()).not.toContain('Resting HR');
    expect(wrapper.text()).not.toContain('Body Battery');
    expect(wrapper.text()).not.toContain('Hydration');
  });

  it('renders RecentActivitiesCard rows with tabular telemetry', async () => {
    const api = createMockDashboardApi();
    const activities = await api.listRecentActivities(5);
    const router = createTestRouter();

    const wrapper = mount(RecentActivitiesCard, {
      props: { activities: activities.items, units: 'metric' },
      global: { plugins: [router] },
    });

    expect(wrapper.text()).toContain('Morning Table Mesa Threshold');
    expect(wrapper.text()).toContain('10.42 km');
    expect(wrapper.findAll('tbody tr')).toHaveLength(5);
  });
});
