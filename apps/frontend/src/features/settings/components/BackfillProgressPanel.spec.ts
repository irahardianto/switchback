import { describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { createMemoryHistory, createRouter } from 'vue-router';
import type { BackfillRunSnapshot, BackfillState } from '@/features/dashboard';
import BackfillProgressPanel from './BackfillProgressPanel.vue';

function makeRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/readiness', component: { template: '<div />' } },
      { path: '/coach', component: { template: '<div />' } },
    ],
  });
}

function makeBackfill(overrides: Partial<BackfillState> = {}): BackfillState {
  return {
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
    ...overrides,
  };
}

const BASE_RUN: BackfillRunSnapshot = {
  phase: 'running',
  currentChunkLabel: 'Mar–Apr 2025',
  retryAfterSecs: 0,
  retryReason: null,
  errorMessage: null,
  failedChunkLabel: null,
  failedChunkNumber: null,
  completionDismissed: false,
};

describe('BackfillProgressPanel', () => {
  it('renders GPU scaleX progressbar, rate limit notice, and emits pause/stop', async () => {
    const router = makeRouter();
    const wrapper = mount(BackfillProgressPanel, {
      props: {
        mode: 'rate_limited',
        backfill: makeBackfill(),
        runState: {
          ...BASE_RUN,
          phase: 'rate_limited',
          retryReason: 'rate_limit',
          retryAfterSecs: 42,
        },
        coverageRangeLabel: 'May 1, 2025 – Jan 2, 2027',
      },
      global: { plugins: [router] },
    });

    const bar = wrapper.get('[role="progressbar"]');
    expect(bar.attributes('aria-valuenow')).toBe('33');
    expect(wrapper.get('.sb-bf-fill').attributes('style')).toContain('scaleX(');
    expect(wrapper.text()).toContain('Garmin rate limit reached');
    expect(wrapper.text()).toContain('42s');
    expect(wrapper.text()).toContain('Syncing Mar–Apr 2025');

    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Pause'))
      ?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Stop'))
      ?.trigger('click');
    expect(wrapper.emitted('pause')).toHaveLength(1);
    expect(wrapper.emitted('requestStop')).toHaveLength(1);
  });

  it('renders calm sync_busy copy on 409 conflict and interrupted resume/pause/stop actions', async () => {
    const router = makeRouter();
    const busy = mount(BackfillProgressPanel, {
      props: {
        mode: 'rate_limited',
        backfill: makeBackfill(),
        runState: {
          ...BASE_RUN,
          phase: 'rate_limited',
          retryReason: 'sync_busy',
          retryAfterSecs: 3,
        },
        coverageRangeLabel: 'May 1, 2025 – Jan 2, 2027',
      },
      global: { plugins: [router] },
    });
    expect(busy.text()).toContain('Another sync is currently running — retrying chunk 7 in 3s');
    expect(busy.text()).not.toContain('Garmin rate limit reached');

    const interrupted = mount(BackfillProgressPanel, {
      props: {
        mode: 'interrupted',
        backfill: makeBackfill(),
        runState: { ...BASE_RUN, phase: 'idle', currentChunkLabel: '' },
        coverageRangeLabel: 'May 1, 2025 – Jan 2, 2027',
      },
      global: { plugins: [router] },
    });
    expect(interrupted.text()).toContain('Import in progress');
    expect(interrupted.text()).toContain(
      '6 of 18 chunks completed · Resume in this tab or let scheduled sync continue in background',
    );
    await interrupted
      .findAll('button')
      .find((b) => b.text().includes('Resume Import'))
      ?.trigger('click');
    await interrupted
      .findAll('button')
      .find((b) => b.text().includes('Pause'))
      ?.trigger('click');
    await interrupted
      .findAll('button')
      .find((b) => b.text().includes('Stop'))
      ?.trigger('click');
    expect(interrupted.emitted('retry')).toHaveLength(1);
    expect(interrupted.emitted('pause')).toHaveLength(1);
    expect(interrupted.emitted('requestStop')).toHaveLength(1);
  });

  it('renders paused, completed, and failed states with correct actions and links', async () => {
    const router = makeRouter();
    const paused = mount(BackfillProgressPanel, {
      props: {
        mode: 'paused',
        backfill: makeBackfill({ status: 'paused' }),
        runState: { ...BASE_RUN, phase: 'paused' },
        coverageRangeLabel: 'May 1, 2025 – Jan 2, 2027',
      },
      global: { plugins: [router] },
    });
    expect(paused.text()).toContain('Progress is saved');
    await paused
      .findAll('button')
      .find((b) => b.text().includes('Resume Import'))
      ?.trigger('click');
    expect(paused.emitted('resume')).toHaveLength(1);

    const completed = mount(BackfillProgressPanel, {
      props: {
        mode: 'completed',
        backfill: makeBackfill({ status: 'completed', chunks_completed: 18 }),
        runState: { ...BASE_RUN, phase: 'completed' },
        coverageRangeLabel: 'Jan 1, 2024 – Jan 2, 2027',
      },
      global: { plugins: [router] },
    });
    expect(completed.find('a[href="/readiness?view=comparisons"]').exists()).toBe(true);
    expect(completed.find('a[href="/coach"]').exists()).toBe(true);
    await completed.get('button[aria-label="Dismiss completion banner"]').trigger('click');
    expect(completed.emitted('dismissCompletion')).toHaveLength(1);

    const failed = mount(BackfillProgressPanel, {
      props: {
        mode: 'failed',
        backfill: makeBackfill(),
        runState: {
          ...BASE_RUN,
          phase: 'failed',
          failedChunkNumber: 7,
          failedChunkLabel: 'Mar–Apr 2025',
          errorMessage: 'Upstream timeout',
        },
        coverageRangeLabel: 'May 1, 2025 – Jan 2, 2027',
      },
      global: { plugins: [router] },
    });
    expect(failed.get('[role="alert"]').text()).toContain('Upstream timeout');
    await failed
      .findAll('button')
      .find((b) => b.text().includes('Retry Chunk 7'))
      ?.trigger('click');
    expect(failed.emitted('retry')).toHaveLength(1);
  });
});
