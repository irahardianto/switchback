import { afterEach, describe, expect, it } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { AUTH_API_KEY } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { COACH_API_KEY } from '@/features/coach';
import { createMockCoachApi } from '@/features/coach/api/mock';
import GlossaryView from '@/views/GlossaryView.vue';

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div />' } },
      { path: '/readiness', component: { template: '<div />' } },
      { path: '/plans', component: { template: '<div />' } },
      { path: '/proposals', component: { template: '<div />' } },
      { path: '/activities', component: { template: '<div />' } },
      { path: '/coach', component: { template: '<div />' } },
      { path: '/glossary', name: 'glossary', component: GlossaryView },
      { path: '/settings', component: { template: '<div />' } },
      { path: '/login', component: { template: '<div />' } },
    ],
  });
}

describe('GlossaryView', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('should render all glossary terms, filter by search and category, and highlight deep-linked hash term', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const router = createTestRouter();
    await router.push('/glossary#atl');
    await router.isReady();

    const wrapper = mount(GlossaryView, {
      attachTo: document.body,
      global: {
        plugins: [pinia, router],
        provide: {
          [AUTH_API_KEY as symbol]: createMockAuthApi(),
          [COACH_API_KEY as symbol]: createMockCoachApi({ chunkDelayMs: 0 }),
        },
      },
    });

    await flushPromises();

    expect(wrapper.get('h1').text()).toBe('Training Glossary');
    expect(wrapper.get('#atl').classes()).toContain('sb-glossary-term--highlighted');

    // Category filter narrows to Recovery & Physiology
    const physChip = wrapper
      .findAll('button[aria-pressed]')
      .find((btn) => btn.text().includes('Recovery & Physiology'));
    await physChip?.trigger('click');
    expect(physChip?.attributes('aria-pressed')).toBe('true');
    expect(wrapper.find('#hrv').exists()).toBe(true);
    expect(wrapper.find('#acwr').exists()).toBe(false);

    // Deep-linking via ?term= while a conflicting filter is active clears filters so target is visible
    await router.push('/glossary?term=acwr');
    await flushPromises();
    expect(wrapper.find('#acwr').exists()).toBe(true);
    expect(wrapper.get('#acwr').classes()).toContain('sb-glossary-term--highlighted');

    // Search shows empty state when no term matches, and reset restores all
    const searchInput = wrapper.get('#glossary-search');
    await searchInput.setValue('nonexistentterm123');
    expect(wrapper.text()).toContain('No matching glossary terms');

    const resetBtn = wrapper.findAll('button').find((b) => b.text().includes('Reset filters'));
    await resetBtn?.trigger('click');
    expect(wrapper.find('#acwr').exists()).toBe(true);
    expect(wrapper.find('#hrv').exists()).toBe(true);

    // Jumping to a related term updates hash and highlight
    const tsbJump = wrapper
      .findAll('.sb-glossary__jump-pill')
      .find((b) => b.text().trim() === 'TSB');
    await tsbJump?.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.hash).toBe('#tsb');
    expect(wrapper.get('#tsb').classes()).toContain('sb-glossary-term--highlighted');

    wrapper.unmount();
  });
});
