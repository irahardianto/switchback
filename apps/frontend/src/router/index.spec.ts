import { beforeEach, describe, expect, it } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { AUTH_API_KEY, useAuthStore } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { router } from './index';

describe('router', () => {
  beforeEach(() => {
    window.sessionStorage.clear();
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp({ template: '<div />' });
    app.use(pinia);
    app.provide(AUTH_API_KEY, createMockAuthApi());
  });

  it('should define lazy-loaded application routes including catch-all redirect', () => {
    const paths = router.getRoutes().map((r) => r.path);
    expect(paths).toContain('/login');
    expect(paths).toContain('/');
    expect(paths).toContain('/readiness');
    expect(paths).toContain('/plans');
    expect(paths).toContain('/proposals');
    expect(paths).toContain('/activities');
    expect(paths).toContain('/activities/:id');
    expect(paths).toContain('/coach');
    expect(paths).toContain('/glossary');
    expect(paths).toContain('/settings');
  });

  it('should redirect unauthenticated navigation to login with redirect query for non-root paths', async () => {
    await router.push('/plans?tab=active');
    expect(router.currentRoute.value.name).toBe('login');
    expect(router.currentRoute.value.query['redirect']).toBe('/plans?tab=active');
    expect(document.title).toBe('Sign In — Switchback');

    await router.push('/');
    expect(router.currentRoute.value.name).toBe('login');
    expect(router.currentRoute.value.query['redirect']).toBeUndefined();
  });

  it('should redirect authenticated users away from login respecting safe redirect paths', async () => {
    const authStore = useAuthStore();
    await authStore.bootstrap();
    await authStore.signInDev();

    await router.push('/login?redirect=/plans');
    expect(router.currentRoute.value.name).toBe('plans');
    expect(document.title).toBe('Plans — Switchback');

    await router.push('/login?redirect=https://evil.example');
    expect(router.currentRoute.value.name).toBe('dashboard');
    expect(document.title).toBe('Today — Switchback');
  });

  it('should resolve settings route name and title metadata', () => {
    const route = router.resolve('/settings');
    expect(route.name).toBe('settings');
    expect(route.meta['title']).toBe('Settings');
  });
});
