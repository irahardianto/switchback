import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { useToast } from '@/composables/useToast';
import { AUTH_API_KEY } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { LifeEventModal, READINESS_API_KEY, ReadinessHeroCard } from '@/features/readiness';
import type { ReadinessApi } from '@/features/readiness';
import { createMockReadinessApi } from '@/features/readiness/api/mock';
import { DASHBOARD_API_KEY } from './api';
import type { DashboardApi } from './api';
import { createMockDashboardApi } from './api/mock';
import ProactiveProposalBanner from './components/ProactiveProposalBanner.vue';
import SyncNowControl from './components/SyncNowControl.vue';
import DashboardView from '@/views/DashboardView.vue';

vi.mock('vue-chartjs', () => ({
  Chart: {
    name: 'MockChart',
    props: ['data', 'options', 'type'],
    template: '<div class="mock-chart" />',
  },
}));

function createDashboardRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: DashboardView },
      { path: '/readiness', component: { template: '<div>Readiness</div>' } },
      { path: '/plans', component: { template: '<div>Plans</div>' } },
      { path: '/proposals', component: { template: '<div>Proposals</div>' } },
      { path: '/activities', component: { template: '<div>Activities</div>' } },
      { path: '/activities/:id', component: { template: '<div>Activity</div>' } },
      { path: '/coach', component: { template: '<div>Coach</div>' } },
      { path: '/glossary', component: { template: '<div>Glossary</div>' } },
      { path: '/settings', component: { template: '<div>Settings</div>' } },
      { path: '/login', component: { template: '<div>Login</div>' } },
    ],
  });
}

async function mountDashboard(dashApi: DashboardApi, readinessApi?: ReadinessApi | null) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const router = createDashboardRouter();
  await router.push('/');
  await router.isReady();

  const provide: Record<symbol, unknown> = {
    [AUTH_API_KEY as symbol]: createMockAuthApi(),
    [DASHBOARD_API_KEY as symbol]: dashApi,
  };
  if (readinessApi !== null) {
    provide[READINESS_API_KEY as symbol] = readinessApi ?? createMockReadinessApi();
  }

  const wrapper = mount(DashboardView, {
    global: {
      plugins: [pinia, router],
      provide,
      stubs: {
        Teleport: true,
      },
    },
  });
  await flushPromises();
  return { wrapper, router };
}

describe('DashboardView', () => {
  afterEach(() => {
    useToast().clearAll();
    document.body.innerHTML = '';
    document.body.style.overflow = '';
  });

  it('should render Today brief, proposal banner, unified schedule, active plans, and accept proposal', async () => {
    const { wrapper } = await mountDashboard(createMockDashboardApi());

    expect(wrapper.get('h1').text()).toMatch(/Good (morning|afternoon|evening)/);
    expect(wrapper.text()).toContain("Swap today's threshold run for Easy Zone 2");
    expect(wrapper.text()).toContain('Spring Half Marathon — Sub 1:45');
    expect(wrapper.text()).toContain('Morning Table Mesa Threshold');

    const acceptBtn = wrapper.findAll('button').find((b) => b.text().includes('Accept Adaptation'));
    await acceptBtn?.trigger('click');
    await flushPromises();

    expect(wrapper.text()).toContain('All Clear');
    expect(wrapper.text()).toContain('Easy Aerobic Zone 2');
    wrapper.unmount();
  });

  it('should handle sync success, dismiss proposal, discuss proposal, and log life event modal', async () => {
    const dashApi = createMockDashboardApi();
    const readinessApi = createMockReadinessApi();
    const { wrapper, router } = await mountDashboard(dashApi, readinessApi);

    const syncControl = wrapper.findComponent(SyncNowControl);
    syncControl.vm.$emit('sync');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Garmin sync completed')).toBe(true);

    // Open LifeEventModal from ReadinessHeroCard and submit a new event.
    wrapper.findComponent(ReadinessHeroCard).vm.$emit('logLifeEvent');
    await flushPromises();
    const lifeModal = wrapper.findComponent(LifeEventModal);
    expect(lifeModal.props('modelValue')).toBe(true);

    lifeModal.vm.$emit('create', {
      kind: 'travel',
      title: 'Flight to Boulder',
      start_date: '2026-12-31',
      severity: 'moderate',
      evaluate_proposals: true,
    });
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Life event logged')).toBe(true);

    // Dismiss proposal
    wrapper.findComponent(ProactiveProposalBanner).vm.$emit('dismiss', 'prop-1');
    await flushPromises();

    // Discuss proposal routes to /coach
    const freshApi = createMockDashboardApi();
    const pendingId = (await freshApi.listPendingProposals()).items[0]?.proposal_id;
    if (!pendingId) throw new Error('Expected pending proposal');
    const fresh = await mountDashboard(freshApi);
    fresh.wrapper.findComponent(ProactiveProposalBanner).vm.$emit('discuss', pendingId);
    await flushPromises();
    expect(fresh.router.currentRoute.value.path).toBe('/coach');

    expect(router.currentRoute.value.path).toBe('/');
    wrapper.unmount();
    fresh.wrapper.unmount();
  });

  it('should redirect to readiness when logging life event without ReadinessApi and surface mutation errors', async () => {
    const dashApi = createMockDashboardApi();
    vi.spyOn(dashApi, 'triggerSync').mockRejectedValue(new Error('Cooldown active'));
    vi.spyOn(dashApi, 'acceptProposal').mockRejectedValue(new Error('Accept err'));
    vi.spyOn(dashApi, 'dismissProposal').mockRejectedValue(new Error('Dismiss err'));
    vi.spyOn(dashApi, 'escalateProposal').mockRejectedValue(new Error('Escalate err'));

    const { wrapper, router } = await mountDashboard(dashApi, null);

    wrapper.findComponent(SyncNowControl).vm.$emit('sync');
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Sync attention needed')).toBe(true);

    wrapper.findComponent(ProactiveProposalBanner).vm.$emit('accept', 'prop-1');
    wrapper.findComponent(ProactiveProposalBanner).vm.$emit('dismiss', 'prop-1');
    wrapper.findComponent(ProactiveProposalBanner).vm.$emit('discuss', 'prop-1');
    await flushPromises();

    expect(useToast().toasts.value.some((t) => t.title === 'Failed to apply adaptation')).toBe(
      true,
    );
    expect(useToast().toasts.value.some((t) => t.title === 'Failed to dismiss proposal')).toBe(
      true,
    );
    expect(useToast().toasts.value.some((t) => t.title === 'Unable to open Coach')).toBe(true);

    wrapper.findComponent(ReadinessHeroCard).vm.$emit('logLifeEvent');
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/readiness');
    wrapper.unmount();
  });

  it('should render inline section error states and retry controls when dashboard endpoints fail', async () => {
    const dashApi = createMockDashboardApi();
    vi.spyOn(dashApi, 'getReadinessOverview').mockRejectedValue(new Error('Readiness down'));
    vi.spyOn(dashApi, 'listPendingProposals').mockRejectedValue(new Error('Proposals down'));
    vi.spyOn(dashApi, 'getReadinessTrends').mockRejectedValue(new Error('Trends down'));
    vi.spyOn(dashApi, 'getSchedule').mockRejectedValue(new Error('Schedule down'));
    vi.spyOn(dashApi, 'listActivePlans').mockRejectedValue(new Error('Plans down'));
    vi.spyOn(dashApi, 'listRecentActivities').mockRejectedValue(new Error('Activities down'));

    const { wrapper } = await mountDashboard(dashApi);

    expect(wrapper.text()).toContain('Readiness down');
    expect(wrapper.text()).toContain('Proposals down');
    expect(wrapper.text()).toContain('Trends down');
    expect(wrapper.text()).toContain('Schedule down');
    expect(wrapper.text()).toContain('Plans down');
    expect(wrapper.text()).toContain('Activities down');

    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry readiness'))
      ?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry proposals'))
      ?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry telemetry'))
      ?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry schedule'))
      ?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry plans'))
      ?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry activities'))
      ?.trigger('click');
    await flushPromises();
    wrapper.unmount();
  });

  it('should link global empty state CTA to /settings#data-sync with 42-day default copy', async () => {
    const dashApi = createMockDashboardApi();
    vi.spyOn(dashApi, 'getReadinessOverview').mockResolvedValue(null as never);
    vi.spyOn(dashApi, 'getReadinessTrends').mockResolvedValue({
      days: 42,
      start_date: '2026-11-20',
      end_date: '2026-12-31',
      points: [],
    });
    vi.spyOn(dashApi, 'listActivePlans').mockResolvedValue({ items: [] });
    vi.spyOn(dashApi, 'listRecentActivities').mockResolvedValue({
      items: [],
      next_cursor: null,
      has_more: false,
      total_count: 0,
    });
    vi.spyOn(dashApi, 'listPendingProposals').mockResolvedValue({
      items: [],
      next_cursor: null,
      has_more: false,
      total_count: 0,
    });

    const { wrapper, router } = await mountDashboard(dashApi);
    expect(wrapper.text()).toContain('42-day sync');
    expect(wrapper.text()).toContain('expandable up to 5 years');

    const cta = wrapper
      .findAll('button')
      .find((b) => b.text().includes('Configure Garmin in Settings'));
    await cta?.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.fullPath).toBe('/settings#data-sync');
    wrapper.unmount();
  });
});
