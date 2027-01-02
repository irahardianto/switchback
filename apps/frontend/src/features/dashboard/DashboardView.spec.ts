import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { AUTH_API_KEY } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { READINESS_API_KEY } from '@/features/readiness';
import { createMockReadinessApi } from '@/features/readiness/api/mock';
import { DASHBOARD_API_KEY } from './api';
import { createMockDashboardApi } from './api/mock';
import DashboardView from '@/views/DashboardView.vue';

vi.mock('vue-chartjs', () => ({
  Chart: {
    name: 'MockChart',
    props: ['data', 'options', 'type'],
    template: '<div class="mock-chart" />',
  },
}));

describe('DashboardView', () => {
  afterEach(() => {
    document.body.innerHTML = '';
    document.body.style.overflow = '';
  });

  it('renders Today brief, proposal banner, unified schedule, active plans, and accepts proposal', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: DashboardView },
        { path: '/readiness', component: { template: '<div />' } },
        { path: '/plans', component: { template: '<div />' } },
        { path: '/proposals', component: { template: '<div />' } },
        { path: '/activities', component: { template: '<div />' } },
        { path: '/activities/:id', component: { template: '<div />' } },
        { path: '/coach', component: { template: '<div />' } },
        { path: '/glossary', component: { template: '<div />' } },
        { path: '/settings', component: { template: '<div />' } },
        { path: '/login', component: { template: '<div />' } },
      ],
    });
    await router.push('/');
    await router.isReady();

    const wrapper = mount(DashboardView, {
      global: {
        plugins: [pinia, router],
        provide: {
          [AUTH_API_KEY as symbol]: createMockAuthApi(),
          [DASHBOARD_API_KEY as symbol]: createMockDashboardApi(),
          [READINESS_API_KEY as symbol]: createMockReadinessApi(),
        },
      },
    });

    await flushPromises();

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
});
