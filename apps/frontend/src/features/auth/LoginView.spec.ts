import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { createMemoryHistory, createRouter } from 'vue-router';
import { AUTH_API_KEY } from './api';
import type { AuthApi } from './api';
import { createMockAuthApi } from './api/mock';
import { useAuthStore } from './store/auth.store';
import LoginView from '@/views/LoginView.vue';

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/login', component: LoginView },
      { path: '/', component: { template: '<div>Dashboard</div>' } },
      { path: '/plans', component: { template: '<div>Plans</div>' } },
    ],
  });
}

async function mountLoginView(api: AuthApi, initialPath = '/login') {
  const pinia = createPinia();
  setActivePinia(pinia);
  const router = createTestRouter();
  await router.push(initialPath);
  await router.isReady();

  const wrapper = mount(LoginView, {
    global: {
      plugins: [pinia, router],
      provide: {
        [AUTH_API_KEY as symbol]: api,
      },
      stubs: {
        Teleport: true,
      },
    },
  });

  return { wrapper, router, store: useAuthStore() };
}

function findButton(wrapper: ReturnType<typeof mount>, text: string) {
  return wrapper.findAll('button').find((b) => b.text().includes(text));
}

describe('LoginView', () => {
  afterEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute('data-theme');
  });

  it('should bootstrap auth config, cycle theme mode, and complete dev sign-in with safe redirect', async () => {
    const api = createMockAuthApi();
    const { wrapper, router } = await mountLoginView(api, '/login?redirect=/plans');
    await flushPromises();

    expect(wrapper.text()).toContain('Dev Sign-In (Local Athlete)');
    expect(wrapper.text()).not.toContain('Continue with Google');

    // Cycle theme button updates aria-label across light -> dark -> system.
    const themeBtn = wrapper.get('.sb-login__theme-btn');
    const initialLabel = themeBtn.attributes('aria-label');
    await themeBtn.trigger('click');
    expect(themeBtn.attributes('aria-label')).not.toBe(initialLabel);
    await themeBtn.trigger('click');
    expect(themeBtn.attributes('aria-label')).toContain('Theme:');

    await findButton(wrapper, 'Dev Sign-In')?.trigger('click');
    await flushPromises();

    expect(router.currentRoute.value.path).toBe('/plans');
    wrapper.unmount();
  });

  it('should ignore unsafe external redirect query values on sign-in', async () => {
    const api = createMockAuthApi();
    const { wrapper, router } = await mountLoginView(api, '/login?redirect=https://evil.example');
    await flushPromises();

    await findButton(wrapper, 'Dev Sign-In')?.trigger('click');
    await flushPromises();

    expect(router.currentRoute.value.path).toBe('/');
    wrapper.unmount();
  });

  it('should handle Google sign-in success and error banner paths', async () => {
    const api = createMockAuthApi();
    vi.spyOn(api, 'getAuthConfig').mockResolvedValue({
      auth_mode: 'firebase',
      dev_login_enabled: false,
      firebase_project_id: 'switchback-prod',
    });
    const signInSpy = vi
      .spyOn(api, 'signInWithGoogle')
      .mockRejectedValueOnce(new Error('Popup closed'))
      .mockResolvedValueOnce('firebase-id-token');

    const { wrapper, router } = await mountLoginView(api, '/login?redirect=/plans');
    await flushPromises();

    const googleBtn = findButton(wrapper, 'Continue with Google');
    expect(googleBtn).toBeDefined();
    await googleBtn?.trigger('click');
    await flushPromises();

    expect(signInSpy).toHaveBeenCalledTimes(1);
    expect(wrapper.find('[role="alert"]').text()).toContain('Popup closed');
    expect(router.currentRoute.value.path).toBe('/login');

    await googleBtn?.trigger('click');
    await flushPromises();
    expect(router.currentRoute.value.path).toBe('/plans');
    wrapper.unmount();
  });

  it('should show error banner and reconnect button when auth config bootstrap fails', async () => {
    const api = createMockAuthApi();
    const configSpy = vi
      .spyOn(api, 'getAuthConfig')
      .mockRejectedValueOnce(new Error('Server unreachable'))
      .mockResolvedValueOnce({
        auth_mode: 'dev_bypass',
        dev_login_enabled: true,
        firebase_project_id: null,
      });

    const { wrapper } = await mountLoginView(api);
    await flushPromises();

    expect(wrapper.find('[role="alert"]').text()).toContain('Server unreachable');
    expect(findButton(wrapper, 'Retry connection')).toBeDefined();
    expect(findButton(wrapper, 'Reconnect to Server')).toBeDefined();

    await findButton(wrapper, 'Retry connection')?.trigger('click');
    await flushPromises();

    // bootstrapAuth guards on initialized=true, so the initial failed call stays surfaced.
    expect(configSpy).toHaveBeenCalledTimes(1);
    expect(wrapper.find('[role="alert"]').text()).toContain('Server unreachable');
    wrapper.unmount();
  });

  it('should surface error banner when dev sign-in fails', async () => {
    const api = createMockAuthApi();
    vi.spyOn(api, 'devLogin').mockRejectedValueOnce(new Error('Dev bypass disabled'));

    const { wrapper, router } = await mountLoginView(api);
    await flushPromises();

    await findButton(wrapper, 'Dev Sign-In')?.trigger('click');
    await flushPromises();

    expect(wrapper.find('[role="alert"]').text()).toContain('Dev bypass disabled');
    expect(router.currentRoute.value.path).toBe('/login');
    wrapper.unmount();
  });
});
