import { afterEach, describe, expect, it, vi } from 'vitest';
import { mount } from '@vue/test-utils';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { BackfillState, HistoryCoverage, SyncStatusResponse } from '@/features/dashboard';
import CoachHistoryChip from './CoachHistoryChip.vue';
import {
  DEFAULT_QUICK_PROMPTS,
  MULTI_YEAR_QUICK_PROMPT,
  buildCoachQuickPrompts,
} from './coachHistoryHelpers';

function makeRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/settings', component: { template: '<div />' } },
    ],
  });
}

const SYNC_STATUS: SyncStatusResponse = {
  is_running: false,
  provider: 'garmin_personal_api',
  provider_mode: 'mock',
  provider_connected: true,
  last_job: null,
  last_successful_sync_at: '2026-12-31T11:00:02Z',
  last_synced_date: '2026-12-31',
  next_morning_sync_at: null,
  next_evening_sync_at: null,
  timezone: 'UTC',
  backfill: null,
};

const ACTIVE_BF: BackfillState = {
  horizon_days: 1095,
  status: 'in_progress',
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

describe('CoachHistoryChip & quick prompts', () => {
  afterEach(() => {
    document.body.innerHTML = '';
    vi.restoreAllMocks();
  });

  it('promotes multi-year quick prompt first only when years_covered >= 2', () => {
    expect(buildCoachQuickPrompts(0)).toEqual(DEFAULT_QUICK_PROMPTS);
    expect(buildCoachQuickPrompts(1)).toEqual(DEFAULT_QUICK_PROMPTS);
    const multiYear = buildCoachQuickPrompts(2);
    expect(multiYear).toHaveLength(4);
    expect(multiYear[0]).toBe(MULTI_YEAR_QUICK_PROMPT);
  });

  it('renders 0-synced, <1y Expand, >=1y, importing, and paused states accurately', () => {
    const router = makeRouter();
    const empty = mount(CoachHistoryChip, {
      props: { coverage: null, syncStatus: { ...SYNC_STATUS, provider_connected: false } },
      global: { plugins: [router] },
    });
    expect(empty.text()).toContain('No history synced yet');
    expect(empty.text()).toContain('Connect');

    const shortCoverage: HistoryCoverage = {
      earliest_activity_date: '2026-11-20',
      earliest_wellness_date: '2026-11-20',
      total_activities: 18,
      total_wellness_days: 42,
      years_covered: [2026],
    };
    const shortChip = mount(CoachHistoryChip, {
      props: { coverage: shortCoverage, syncStatus: SYNC_STATUS },
      global: { plugins: [router] },
    });
    expect(shortChip.text()).toContain('42d synced');
    expect(shortChip.text()).toContain('18 activities');
    expect(shortChip.text()).toContain('Expand');
    expect(shortChip.find('a[href="/settings#data-sync"]').exists()).toBe(true);

    const longCoverage: HistoryCoverage = {
      earliest_activity_date: '2024-01-01',
      earliest_wellness_date: '2024-01-01',
      total_activities: 412,
      total_wellness_days: 1095,
      years_covered: [2026, 2025, 2024],
    };
    const longChip = mount(CoachHistoryChip, {
      props: { coverage: longCoverage, syncStatus: SYNC_STATUS },
      global: { plugins: [router] },
    });
    expect(longChip.text()).toContain('3y synced');
    expect(longChip.text()).not.toContain('Expand');

    const importing = mount(CoachHistoryChip, {
      props: { coverage: shortCoverage, backfill: ACTIVE_BF, syncStatus: SYNC_STATUS },
      global: { plugins: [router] },
    });
    expect(importing.text()).toContain('Importing 6/18');
    expect(importing.text()).toContain('View');

    const paused = mount(CoachHistoryChip, {
      props: {
        coverage: shortCoverage,
        backfill: { ...ACTIVE_BF, status: 'paused' },
        syncStatus: SYNC_STATUS,
      },
      global: { plugins: [router] },
    });
    expect(paused.text()).toContain('Import paused');
    expect(paused.text()).toContain('Resume');
  });

  it('emits typed close event on mobile drawer (<1280px) navigate click only', async () => {
    const router = makeRouter();
    Object.defineProperty(window, 'innerWidth', { value: 390, configurable: true });

    const mobileWrapper = mount(CoachHistoryChip, {
      props: { coverage: null, compactDrawer: true, syncStatus: SYNC_STATUS },
      global: { plugins: [router] },
    });
    await mobileWrapper.get('a').trigger('click');
    expect(mobileWrapper.emitted('navigate')).toHaveLength(1);
    expect(mobileWrapper.emitted('close')).toHaveLength(1);

    Object.defineProperty(window, 'innerWidth', { value: 1440, configurable: true });
    const desktopWrapper = mount(CoachHistoryChip, {
      props: { coverage: null, compactDrawer: true, syncStatus: SYNC_STATUS },
      global: { plugins: [router] },
    });
    await desktopWrapper.get('a').trigger('click');
    expect(desktopWrapper.emitted('navigate')).toHaveLength(1);
    expect(desktopWrapper.emitted('close')).toBeUndefined();
  });
});
