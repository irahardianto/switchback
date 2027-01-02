import { createApp } from 'vue';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { AUTH_API_KEY, useAuthStore } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { COACH_API_KEY, useCoachStore } from '@/features/coach';
import { createMockCoachApi } from '@/features/coach/api/mock';
import { router as appRouter } from '@/router';
import CoachView from '@/views/CoachView.vue';
import AppShell from './AppShell.vue';

function createShellRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', name: 'dashboard', component: { template: '<div />' } },
      { path: '/readiness', name: 'readiness', component: { template: '<div />' } },
      { path: '/plans', name: 'plans', component: { template: '<div />' } },
      { path: '/proposals', name: 'proposals', component: { template: '<div />' } },
      { path: '/activities', name: 'activities', component: { template: '<div />' } },
      { path: '/coach', name: 'coach', component: CoachView },
      { path: '/glossary', name: 'glossary', component: { template: '<div />' } },
      { path: '/settings', name: 'settings', component: { template: '<div />' } },
      { path: '/login', name: 'login', component: { template: '<div />' } },
    ],
  });
}

describe('AppShell, CoachDrawer & Router integration', () => {
  beforeEach(() => {
    window.sessionStorage.clear();
  });

  afterEach(() => {
    document.body.innerHTML = '';
    vi.restoreAllMocks();
  });

  it('mounts CoachPanel in CoachDrawer, handles Escape focus return, backdrop close, and pending badge', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const router = createShellRouter();
    await router.push('/');
    await router.isReady();

    const wrapper = mount(AppShell, {
      attachTo: document.body,
      props: {
        title: 'Today',
        pendingProposalsCount: 3,
      },
      slots: {
        default: '<p>Main dashboard body</p>',
      },
      global: {
        plugins: [pinia, router],
        provide: {
          [AUTH_API_KEY as symbol]: createMockAuthApi(),
          [COACH_API_KEY as symbol]: createMockCoachApi({ chunkDelayMs: 0 }),
        },
      },
    });

    await flushPromises();

    expect(wrapper.text()).toContain('Main dashboard body');
    expect(wrapper.find('.sb-nav-link__badge').text()).toBe('3');
    expect(wrapper.find('#switchback-coach-drawer').exists()).toBe(false);

    const coachTrigger = wrapper.get('button[aria-controls="switchback-coach-drawer"]');
    (coachTrigger.element as HTMLButtonElement).focus();
    await coachTrigger.trigger('click');
    await flushPromises();

    const drawer = wrapper.get('#switchback-coach-drawer');
    expect(drawer.text()).toContain('Why should I skip threshold intervals today?');

    // Escape closes drawer and restores focus to the trigger button.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(wrapper.find('#switchback-coach-drawer').exists()).toBe(false);
    expect(document.activeElement).toBe(coachTrigger.element);

    // Ctrl+K toggles drawer open; backdrop click closes it.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true }));
    await flushPromises();
    expect(wrapper.find('#switchback-coach-drawer').exists()).toBe(true);

    await wrapper.get('.sb-coach-backdrop').trigger('click');
    await flushPromises();
    expect(wrapper.find('#switchback-coach-drawer').exists()).toBe(false);

    wrapper.unmount();
  });

  it('closes open CoachDrawer on navigation to /coach and avoids duplicate drawer on /coach', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const router = createShellRouter();
    await router.push('/');
    await router.isReady();

    const wrapper = mount(AppShell, {
      attachTo: document.body,
      props: { title: 'Today' },
      slots: { default: '<textarea aria-label="Primary composer" />' },
      global: {
        plugins: [pinia, router],
        provide: {
          [AUTH_API_KEY as symbol]: createMockAuthApi(),
          [COACH_API_KEY as symbol]: createMockCoachApi({ chunkDelayMs: 0 }),
        },
      },
    });

    const coachTrigger = wrapper.get('button[aria-controls="switchback-coach-drawer"]');
    await coachTrigger.trigger('click');
    await flushPromises();
    expect(wrapper.find('#switchback-coach-drawer').exists()).toBe(true);

    await router.push('/coach');
    await flushPromises();
    expect(wrapper.find('#switchback-coach-drawer').exists()).toBe(false);

    await coachTrigger.trigger('click');
    await flushPromises();
    expect(wrapper.find('#switchback-coach-drawer').exists()).toBe(false);
    expect(document.activeElement).toBe(wrapper.get('main textarea').element);

    wrapper.unmount();
  });

  it('routes Coach query params for plans prompt and conversation_id cleanly to useCoachStore', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const router = createShellRouter();
    const mockCoachApi = createMockCoachApi({ chunkDelayMs: 0 });
    const getConversationSpy = vi.spyOn(mockCoachApi, 'getConversation');

    await router.push({
      path: '/coach',
      query: { context: 'plans', prompt: 'Help me build a new training plan' },
    });
    await router.isReady();

    const wrapper = mount(CoachView, {
      global: {
        plugins: [pinia, router],
        provide: {
          [AUTH_API_KEY as symbol]: createMockAuthApi(),
          [COACH_API_KEY as symbol]: mockCoachApi,
        },
      },
    });

    await flushPromises();
    expect(wrapper.get('main').classes()).toContain('sb-shell__main--flush');
    expect(wrapper.get('h1').text()).toBe('AI Coach');
    const coachStore = useCoachStore();
    expect(coachStore.draftPrompt).toBe('Help me build a new training plan');
    expect(coachStore.pendingContext?.title).toBe('Plan Builder');
    expect(getConversationSpy).not.toHaveBeenCalled();

    const listed = await mockCoachApi.listConversations({ limit: 5 });
    const firstId = listed.items[0]?.conversation_id;
    expect(firstId).toBeDefined();

    await router.push({
      path: '/coach',
      query: { conversation_id: firstId, proposal_id: 'prop-001' },
    });
    await flushPromises();

    expect(getConversationSpy).toHaveBeenCalledWith(firstId);
    expect(coachStore.activeConversationId).toBe(firstId);

    wrapper.unmount();
  });

  it('registers all 10 lazy views without placeholders and enforces auth redirects safely', async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp({ render: () => null });
    app.use(pinia);
    app.provide(AUTH_API_KEY, createMockAuthApi());
    const authStore = app.runWithContext(() => useAuthStore(pinia));
    await authStore.bootstrap();

    const expectedNames = [
      'login',
      'dashboard',
      'readiness',
      'plans',
      'proposals',
      'activities',
      'activity-detail',
      'coach',
      'glossary',
      'settings',
    ];
    for (const name of expectedNames) {
      const record = appRouter.getRoutes().find((r) => r.name === name);
      expect(record).toBeDefined();
      expect(typeof record?.components?.['default']).toBe('function');
    }

    // Unauthenticated navigation redirects to /login with target query.
    await appRouter.push('/plans');
    expect(appRouter.currentRoute.value.name).toBe('login');
    expect(appRouter.currentRoute.value.query['redirect']).toBe('/plans');

    // Authenticated user on /login with unsafe redirect falls back to dashboard.
    await authStore.signInDev();

    await appRouter.push({ name: 'login', query: { redirect: '//evil.example' } });
    expect(appRouter.currentRoute.value.name).toBe('dashboard');

    await appRouter.push({ name: 'login', query: { redirect: '/\\evil.example' } });
    expect(appRouter.currentRoute.value.name).toBe('dashboard');

    await appRouter.push({ name: 'login', query: { redirect: '/readiness' } });
    expect(appRouter.currentRoute.value.name).toBe('readiness');

    await authStore.signOut();
  });
});
