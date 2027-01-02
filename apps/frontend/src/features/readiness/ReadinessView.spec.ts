import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { AUTH_API_KEY } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { READINESS_API_KEY } from './api';
import { createMockReadinessApi } from './api/mock';
import ReadinessView from '@/views/ReadinessView.vue';

vi.mock('vue-chartjs', () => ({
  Chart: {
    name: 'MockChart',
    props: ['data', 'options', 'type'],
    template: '<div class="mock-chart" />',
  },
  Line: {
    name: 'MockLine',
    props: ['data', 'options', 'plugins'],
    template: '<div class="mock-line" />',
  },
}));

describe('ReadinessView', () => {
  afterEach(() => {
    document.body.innerHTML = '';
    document.body.style.overflow = '';
  });

  it('loads and renders hero score, physiology trends, charts, and life-event log', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const router = createRouter({
      history: createMemoryHistory(),
      routes: [
        { path: '/', component: { template: '<div />' } },
        { path: '/readiness', component: ReadinessView },
        { path: '/plans', component: { template: '<div />' } },
        { path: '/proposals', component: { template: '<div />' } },
        { path: '/activities', component: { template: '<div />' } },
        { path: '/coach', component: { template: '<div />' } },
        { path: '/glossary', component: { template: '<div />' } },
        { path: '/settings', component: { template: '<div />' } },
        { path: '/login', component: { template: '<div />' } },
      ],
    });
    await router.push('/readiness');
    await router.isReady();

    const wrapper = mount(ReadinessView, {
      global: {
        plugins: [pinia, router],
        provide: {
          [AUTH_API_KEY as symbol]: createMockAuthApi(),
          [READINESS_API_KEY as symbol]: createMockReadinessApi(),
        },
      },
    });

    await flushPromises();

    expect(wrapper.get('h1').text()).toContain('Readiness & Recovery');
    expect(wrapper.text()).toContain('52');
    expect(wrapper.text()).toContain('Caution');
    expect(wrapper.text()).toContain('HRV (Overnight)');
    expect(wrapper.text()).toContain('Body Battery');
    expect(wrapper.text()).toContain('Red-eye flight to Denver');

    // Switch window to 90d
    const btn90 = wrapper.findAll('[role="radio"]').find((b) => b.text().trim() === '90d');
    await btn90?.trigger('click');
    await flushPromises();
    expect(btn90?.attributes('aria-checked')).toBe('true');

    wrapper.unmount();
  });
});
