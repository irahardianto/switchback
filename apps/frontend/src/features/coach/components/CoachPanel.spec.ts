import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { describe, expect, it, vi } from 'vitest';
import { createMemoryHistory, createRouter } from 'vue-router';
import { COACH_API_KEY } from '../api';
import { createMockCoachApi } from '../api/mock';
import { useCoachStore } from '../store/coach.store';
import CoachPanel from './CoachPanel.vue';

function makeTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/coach', component: { template: '<div />' } },
    ],
  });
}

describe('CoachPanel', () => {
  it('loads seeded conversation, streams a reply, and handles inline proposal acceptance', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const router = makeTestRouter();
    await router.push('/');
    await router.isReady();

    const mockApi = createMockCoachApi({ chunkDelayMs: 0 });
    const wrapper = mount(CoachPanel, {
      props: { compact: true },
      global: {
        plugins: [pinia, router],
        provide: {
          [COACH_API_KEY as symbol]: mockApi,
        },
      },
    });

    await flushPromises();

    // Auto-loaded initial seeded conversation
    expect(wrapper.text()).toContain('Why should I skip threshold intervals today?');
    expect(wrapper.text()).toContain('Hip Hinge Mobility Drill');

    // Accept the seeded inline proposal
    const acceptBtn = wrapper
      .findAll('button')
      .find((btn) => btn.text().includes('Accept Adaptation'));
    expect(acceptBtn).toBeDefined();
    await acceptBtn?.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('Applied');

    // Send a new prompt asking for form cues
    const textarea = wrapper.find('textarea');
    await textarea.setValue('Give me a glute activation drill');
    await textarea.trigger('keydown', { key: 'Enter', shiftKey: false });
    await flushPromises();

    expect(wrapper.text()).toContain('Single-Leg Glute Bridge');
    const safeLinks = wrapper.findAll('a[href^="https://www.youtube.com/results?search_query="]');
    expect(safeLinks.length).toBeGreaterThanOrEqual(2);
  });

  it('preserves prefilled openWithContext prompt without overwriting with initial conversation', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const router = makeTestRouter();
    await router.push('/');
    await router.isReady();

    const mockApi = createMockCoachApi({ chunkDelayMs: 0 });
    vi.spyOn(mockApi, 'getConversation');

    const wrapper = mount(CoachPanel, {
      global: {
        plugins: [pinia, router],
        provide: {
          [COACH_API_KEY as symbol]: mockApi,
        },
      },
    });

    const store = useCoachStore();
    store.openWithContext('Explain today’s caution proposal', {
      proposalId: 'prop-001',
      planId: 'plan-hm-2027',
    });

    await flushPromises();
    const textarea = wrapper.find('textarea');
    expect((textarea.element as HTMLTextAreaElement).value).toBe(
      'Explain today’s caution proposal',
    );
  });

  it('renders CoachHistoryChip and promotes multi-year quick prompt when >= 2 years covered', async () => {
    const { DASHBOARD_API_KEY } = await import('@/features/dashboard');
    const { createMockDashboardApi } = await import('@/features/dashboard/api/mock');
    const dashApi = createMockDashboardApi();
    vi.spyOn(dashApi, 'getHistoryCoverage').mockResolvedValue({
      earliest_activity_date: '2024-01-01',
      earliest_wellness_date: '2024-01-01',
      total_activities: 412,
      total_wellness_days: 1095,
      years_covered: [2026, 2025, 2024],
    });
    const coachApi = createMockCoachApi({ chunkDelayMs: 0 });
    vi.spyOn(coachApi, 'listConversations').mockResolvedValue({
      items: [],
      next_cursor: null,
      has_more: false,
      total_count: 0,
    });

    const pinia = createPinia();
    setActivePinia(pinia);
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: { template: '<div />' } },
        { path: '/coach', component: { template: '<div />' } },
        { path: '/settings', component: { template: '<div />' } },
      ],
    });
    await router.push('/coach');
    await router.isReady();

    const wrapper = mount(CoachPanel, {
      global: {
        plugins: [pinia, router],
        provide: {
          [COACH_API_KEY as symbol]: coachApi,
          [DASHBOARD_API_KEY as symbol]: dashApi,
        },
      },
    });
    await flushPromises();

    expect(wrapper.text()).toContain('3y synced');
    const chips = wrapper.findAll('.sb-composer__chip');
    expect(chips).toHaveLength(4);
    expect(chips[0]?.text()).toBe('Compare my fitness & volume vs last year');
  });
});
