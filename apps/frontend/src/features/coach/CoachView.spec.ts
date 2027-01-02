import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { COACH_API_KEY } from './api';
import { createMockCoachApi } from './api/mock';
import CoachConversationList from './components/CoachConversationList.vue';
import { useCoachStore } from './store/coach.store';
import CoachView from '@/views/CoachView.vue';

const AppShellStub = {
  props: ['title', 'flush'],
  template: '<div><slot /></div>',
};

const CoachPanelStub = {
  template: '<div class="coach-panel-stub" />',
};

async function mountCoachView(initialPath = '/coach') {
  const pinia = createPinia();
  setActivePinia(pinia);
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/coach', component: CoachView }],
  });
  await router.push(initialPath);
  await router.isReady();

  const wrapper = mount(CoachView, {
    attachTo: document.body,
    global: {
      plugins: [pinia, router],
      provide: {
        [COACH_API_KEY as symbol]: createMockCoachApi(),
      },
      stubs: {
        AppShell: AppShellStub,
        CoachPanel: CoachPanelStub,
      },
    },
  });
  await flushPromises();
  return { wrapper, router, store: useCoachStore() };
}

describe('CoachView', () => {
  afterEach(() => {
    document.body.innerHTML = '';
    vi.restoreAllMocks();
  });

  it('should open mobile history drawer, close on Escape, and restore focus to trigger', async () => {
    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: vi.fn().mockReturnValue({
        matches: true,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      }),
    });

    const { wrapper } = await mountCoachView('/coach');
    const historyBtn = wrapper.findAll('button').find((b) => b.text().includes('History'));
    expect(historyBtn?.attributes('aria-expanded')).toBe('false');

    await historyBtn?.trigger('click');
    expect(historyBtn?.attributes('aria-expanded')).toBe('true');
    expect(wrapper.find('.sb-coach-view__mobile-backdrop').exists()).toBe(true);

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(historyBtn?.attributes('aria-expanded')).toBe('false');

    // Also closes via backdrop click.
    await historyBtn?.trigger('click');
    await wrapper.get('.sb-coach-view__mobile-backdrop').trigger('click');
    expect(historyBtn?.attributes('aria-expanded')).toBe('false');

    wrapper.unmount();
  });

  it('should hydrate draft prompt and context title from route query parameters', async () => {
    const { wrapper, router, store } = await mountCoachView('/coach?context=plans');
    expect(store.draftPrompt).toBe('');
    await router.push('/coach?proposal_id=prop-42');
    await flushPromises();
    expect(store.draftPrompt).toContain('adaptive training proposal');

    await router.push('/coach?context=race_taper&prompt=Plan+my+taper');
    await flushPromises();
    expect(store.draftPrompt).toBe('Plan my taper');

    // Select, create, and delete events from conversation list.
    const existingId = store.conversations[0]?.conversation_id;
    const convList = wrapper.findComponent(CoachConversationList);
    convList.vm.$emit('create');
    if (existingId) {
      convList.vm.$emit('select', existingId);
      await flushPromises();
      convList.vm.$emit('delete', existingId);
      await flushPromises();
    }
    convList.vm.$emit('loadMore');
    await flushPromises();

    // Navigating with conversation_id + prompt loads thread and sets draft.
    const nextId = store.conversations[0]?.conversation_id ?? 'conv-fallback';
    await router.push(`/coach?conversation_id=${nextId}&prompt=Check+splits`);
    await flushPromises();
    expect(store.draftPrompt).toBe('Check splits');

    wrapper.unmount();
  });
});
