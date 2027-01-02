import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { BackfillRunSnapshot, BackfillState, SyncStatusResponse } from '@/features/dashboard';
import DataSyncCard from './DataSyncCard.vue';

function makeRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/settings', component: { template: '<div />' } },
      { path: '/readiness', component: { template: '<div />' } },
      { path: '/coach', component: { template: '<div />' } },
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

const IDLE_RUN: BackfillRunSnapshot = {
  phase: 'idle',
  currentChunkLabel: '',
  retryAfterSecs: 0,
  retryReason: null,
  errorMessage: null,
  failedChunkLabel: null,
  failedChunkNumber: null,
  completionDismissed: false,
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

describe('DataSyncCard', () => {
  it('renders loading skeleton, error retry state, and disconnected guidance', async () => {
    const router = makeRouter();
    const loading = mount(DataSyncCard, {
      props: {
        syncStatus: null,
        backfill: null,
        coverage: null,
        runState: IDLE_RUN,
        loadingStatus: true,
      },
      global: { plugins: [router], stubs: { Teleport: true } },
    });
    expect(loading.find('[aria-label="Loading sync status"]').exists()).toBe(true);

    const errored = mount(DataSyncCard, {
      props: {
        syncStatus: null,
        backfill: null,
        coverage: null,
        runState: IDLE_RUN,
        statusError: 'Network down',
      },
      global: { plugins: [router], stubs: { Teleport: true } },
    });
    expect(errored.get('[role="alert"]').text()).toContain('Unable to load sync status');
    await errored
      .findAll('button')
      .find((b) => b.text().includes('Retry'))
      ?.trigger('click');
    expect(errored.emitted('retryStatus')).toHaveLength(1);

    const disconnected = mount(DataSyncCard, {
      props: {
        syncStatus: { ...SYNC_STATUS, provider_connected: false },
        backfill: null,
        coverage: null,
        runState: IDLE_RUN,
      },
      global: { plugins: [router], stubs: { Teleport: true } },
    });
    expect(disconnected.text()).toContain('Configure Garmin');
  });

  it('hides HorizonPicker while running, opens Stop confirmation modal, and emits cancelBackfill', async () => {
    const router = makeRouter();
    const wrapper = mount(DataSyncCard, {
      props: {
        syncStatus: SYNC_STATUS,
        backfill: ACTIVE_BF,
        coverage: {
          earliest_activity_date: '2025-05-01',
          earliest_wellness_date: '2025-05-01',
          total_activities: 412,
          total_wellness_days: 780,
          years_covered: [2026, 2025],
        },
        runState: { ...IDLE_RUN, phase: 'running', currentChunkLabel: 'Mar–Apr 2025' },
      },
      global: { plugins: [router], stubs: { Teleport: true } },
    });

    expect(wrapper.find('[role="radiogroup"]').exists()).toBe(false);
    expect(wrapper.text()).toContain('412 activities');
    expect(wrapper.text()).toContain('780 wellness days');

    await wrapper
      .findAll('button')
      .find((b) => b.text().trim() === 'Stop')
      ?.trigger('click');
    expect(wrapper.text()).toContain('Stop historical import?');

    await wrapper
      .findAll('button')
      .find((b) => b.text().trim() === 'Stop Import')
      ?.trigger('click');
    expect(wrapper.emitted('cancelBackfill')).toHaveLength(1);
  });

  it('persists background-assist toggle when backfill exists and emits syncNow', async () => {
    const router = makeRouter();
    const wrapper = mount(DataSyncCard, {
      props: {
        syncStatus: SYNC_STATUS,
        backfill: { ...ACTIVE_BF, status: 'paused' },
        coverage: null,
        runState: { ...IDLE_RUN, phase: 'paused' },
      },
      global: { plugins: [router], stubs: { Teleport: true } },
    });

    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Sync Now'))
      ?.trigger('click');
    expect(wrapper.emitted('syncNow')).toHaveLength(1);

    await wrapper.get('[role="switch"]').trigger('click');
    expect(wrapper.emitted('updateBackgroundAssist')).toEqual([[false]]);
  });

  it('forwards startBackfill with draft backgroundAssist and exposes focusHeading', async () => {
    const router = makeRouter();
    const wrapper = mount(DataSyncCard, {
      attachTo: document.body,
      props: {
        syncStatus: SYNC_STATUS,
        backfill: null,
        coverage: null,
        runState: IDLE_RUN,
        backfillError: 'Import error notice',
      },
      global: { plugins: [router], stubs: { Teleport: true } },
    });

    expect(wrapper.text()).toContain('Import error notice');
    // Toggle before backfill exists updates local draft without emitting PATCH
    await wrapper.get('[role="switch"]').trigger('click');
    expect(wrapper.emitted('updateBackgroundAssist')).toBeUndefined();

    // Select 3 Years and start import
    const radio3y = wrapper.findAll('[role="radio"]')[3];
    await radio3y?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Import 3 Years'))
      ?.trigger('click');
    expect(wrapper.emitted('startBackfill')).toEqual([[1095, false]]);

    (wrapper.vm as unknown as { focusHeading: () => void }).focusHeading();
    expect(document.activeElement).toBe(wrapper.find('h2').element);
    wrapper.unmount();
  });

  it('triggers syncNow for Import 42d Default when < 42d synced and surfaces interrupted Resume Import', async () => {
    const router = makeRouter();
    const default42 = mount(DataSyncCard, {
      props: {
        syncStatus: SYNC_STATUS,
        backfill: null,
        coverage: {
          earliest_activity_date: '2026-12-20',
          earliest_wellness_date: '2026-12-20',
          total_activities: 5,
          total_wellness_days: 12,
          years_covered: [2026],
        },
        runState: IDLE_RUN,
      },
      global: { plugins: [router], stubs: { Teleport: true } },
    });

    const import42Btn = default42
      .findAll('button')
      .find((b) => b.text().includes('Import 42d Default'));
    expect(import42Btn).toBeDefined();
    await import42Btn?.trigger('click');
    expect(default42.emitted('syncNow')).toHaveLength(1);
    expect(default42.emitted('startBackfill')).toBeUndefined();

    const interrupted = mount(DataSyncCard, {
      props: {
        syncStatus: SYNC_STATUS,
        backfill: ACTIVE_BF,
        coverage: null,
        runState: IDLE_RUN,
      },
      global: { plugins: [router], stubs: { Teleport: true } },
    });
    expect(interrupted.text()).toContain('Import in progress');
    await interrupted
      .findAll('button')
      .find((b) => b.text().includes('Resume Import'))
      ?.trigger('click');
    expect(interrupted.emitted('retryFailedChunk')).toHaveLength(1);
  });
});
