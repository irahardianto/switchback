import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { useToast } from '@/composables/useToast';
import { AUTH_API_KEY } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { READINESS_API_KEY } from './api';
import type { ReadinessApi } from './api';
import { createMockReadinessApi } from './api/mock';
import LifeEventModal from './components/LifeEventModal.vue';
import LifeEventsLogCard from './components/LifeEventsLogCard.vue';
import ReadinessView from '@/views/ReadinessView.vue';

vi.mock('vue-chartjs', () => ({
  Bar: {
    name: 'MockBar',
    props: ['data', 'options'],
    template: '<div class="mock-bar" />',
  },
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

async function mountReadiness(api: ReadinessApi, initialPath = '/readiness') {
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
  await router.push(initialPath);
  await router.isReady();

  const wrapper = mount(ReadinessView, {
    attachTo: document.body,
    global: {
      plugins: [pinia, router],
      provide: {
        [AUTH_API_KEY as symbol]: createMockAuthApi(),
        [READINESS_API_KEY as symbol]: api,
      },
      stubs: {
        Teleport: true,
      },
    },
  });
  await flushPromises();
  return wrapper;
}

describe('ReadinessView', () => {
  afterEach(() => {
    useToast().clearAll();
    document.body.innerHTML = '';
    document.body.style.overflow = '';
  });

  it('should load hero score, physiology trends, charts, life-event log, and switch window', async () => {
    const wrapper = await mountReadiness(createMockReadinessApi());

    expect(wrapper.get('h1').text()).toContain('Readiness & Recovery');
    expect(wrapper.text()).toContain('52');
    expect(wrapper.text()).toContain('Caution');
    expect(wrapper.text()).toContain('HRV (Overnight)');
    expect(wrapper.text()).toContain('Body Battery');
    expect(wrapper.text()).toContain('Red-eye flight to Denver');

    const btn90 = wrapper.findAll('[role="radio"]').find((b) => b.text().trim() === '90d');
    await btn90?.trigger('click');
    await flushPromises();
    expect(btn90?.attributes('aria-checked')).toBe('true');

    wrapper.unmount();
  });

  it('should create, edit, and delete life events with toast notifications', async () => {
    const api = createMockReadinessApi();
    const wrapper = await mountReadiness(api);

    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Log Life Event'))
      ?.trigger('click');
    await flushPromises();

    const modal = wrapper.findComponent(LifeEventModal);
    modal.vm.$emit('create', {
      kind: 'late_night',
      title: 'Late flight arrival',
      start_date: '2026-12-31',
      severity: 'high',
      evaluate_proposals: true,
    });
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Life event logged')).toBe(true);

    // Edit existing event
    const logCard = wrapper.findComponent(LifeEventsLogCard);
    const firstEvent = (await api.listLifeEvents()).items[0];
    if (!firstEvent) throw new Error('Expected life event');
    logCard.vm.$emit('edit', firstEvent);
    await flushPromises();
    expect(modal.props('editingEvent')).toEqual(firstEvent);

    modal.vm.$emit('update', firstEvent.event_id, { title: 'Updated flight note' });
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Life event updated')).toBe(true);

    // Delete event
    logCard.vm.$emit('delete', firstEvent.event_id);
    await flushPromises();
    expect(useToast().toasts.value.some((t) => t.title === 'Life event removed')).toBe(true);
    wrapper.unmount();
  });

  it('should display inline error sections and handle mutation failure paths', async () => {
    const api = createMockReadinessApi();
    vi.spyOn(api, 'getOverview').mockRejectedValue(new Error('Overview down'));
    vi.spyOn(api, 'getTrends').mockRejectedValue(new Error('Trends down'));
    vi.spyOn(api, 'listLifeEvents').mockRejectedValue(new Error('Events down'));
    vi.spyOn(api, 'createLifeEvent').mockRejectedValue(new Error('Create failed'));
    vi.spyOn(api, 'updateLifeEvent').mockRejectedValue(new Error('Update failed'));
    vi.spyOn(api, 'deleteLifeEvent').mockRejectedValue(new Error('Delete failed'));

    const wrapper = await mountReadiness(api);

    expect(wrapper.text()).toContain('Overview down');
    expect(wrapper.text()).toContain('Trends down');
    expect(wrapper.text()).toContain('Events down');

    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry readiness'))
      ?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry charts'))
      ?.trigger('click');
    await wrapper
      .findAll('button')
      .find((b) => b.text().includes('Retry life events'))
      ?.trigger('click');

    const modal = wrapper.findComponent(LifeEventModal);
    modal.vm.$emit('create', {
      kind: 'illness',
      title: 'Cold',
      start_date: '2026-12-31',
      severity: 'low',
      evaluate_proposals: false,
    });
    modal.vm.$emit('update', 'evt-1', { title: 'Cold updated' });
    await flushPromises();
    expect(modal.props('serverError')).toBe('Update failed');

    wrapper.unmount();
  });

  it('should switch to MoM & YoY tab via click and keyboard, step months, and switch year span', async () => {
    const api = createMockReadinessApi();
    const cmpSpy = vi.spyOn(api, 'getComparisons');
    const wrapper = await mountReadiness(api, '/readiness?view=comparisons');

    expect(cmpSpy).toHaveBeenCalledTimes(1);
    expect(wrapper.text()).toContain('Month-over-month momentum');
    expect(wrapper.text()).toContain('Total Load & CTL');
    expect(wrapper.text()).toContain('Multi-Year Comparison');
    expect(wrapper.text()).toContain('Annual & Benchmark Summary');

    // Month stepper moves back one month and re-enables Next month button
    const prevBtn = wrapper.get('button[aria-label="Previous month"]');
    const nextBtn = wrapper.get('button[aria-label="Next month"]');
    expect(nextBtn.attributes('disabled')).toBeDefined();

    await prevBtn.trigger('click');
    await flushPromises();
    expect(wrapper.text()).toContain('Nov 2026');
    expect(nextBtn.attributes('disabled')).toBeUndefined();

    // Year span selector updates comparison years
    const btn3y = wrapper.findAll('[role="radio"]').find((b) => b.text().trim() === '3y');
    await btn3y?.trigger('click');
    await flushPromises();
    expect(btn3y?.attributes('aria-checked')).toBe('true');

    // Keyboard navigation on tablist switches back to Recovery & Baselines and moves DOM focus
    const tablist = wrapper.get('[role="tablist"]');
    await tablist.trigger('keydown', { key: 'ArrowLeft' });
    await flushPromises();
    expect(wrapper.text()).toContain('Physiological baselines');
    expect(document.activeElement?.id).toBe('tab-recovery');

    await tablist.trigger('keydown', { key: 'End' });
    await flushPromises();
    expect(wrapper.text()).toContain('Total Load & CTL');
    expect(document.activeElement?.id).toBe('tab-comparisons');

    await tablist.trigger('keydown', { key: 'Home' });
    await flushPromises();
    expect(wrapper.text()).toContain('Physiological baselines');
    expect(document.activeElement?.id).toBe('tab-recovery');

    wrapper.unmount();
  });
});
