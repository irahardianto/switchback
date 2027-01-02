import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { AUTH_API_KEY, useAuthStore } from '@/features/auth';
import { createMockAuthApi } from '@/features/auth/api/mock';
import { router, scrollToRouteHash } from './index';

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

  it('should scroll to hash anchor with topbar offset and respect reduced motion', () => {
    const scrollSpy = vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
    const target = document.createElement('section');
    target.id = 'data-sync';
    target.getBoundingClientRect = () => ({
      top: 300,
      left: 0,
      bottom: 500,
      right: 200,
      width: 200,
      height: 200,
      x: 0,
      y: 300,
      toJSON: () => ({}),
    });
    document.body.appendChild(target);

    try {
      scrollToRouteHash('#data-sync');
      expect(scrollSpy).toHaveBeenCalledWith({ top: 216, behavior: 'smooth' });

      scrollSpy.mockClear();
      const origDescriptor = Object.getOwnPropertyDescriptor(window, 'matchMedia');
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: vi.fn().mockReturnValue({ matches: true }),
      });
      try {
        scrollToRouteHash('#data-sync');
        expect(scrollSpy).toHaveBeenCalledWith({ top: 216, behavior: 'auto' });
      } finally {
        if (origDescriptor) {
          Object.defineProperty(window, 'matchMedia', origDescriptor);
        } else {
          Reflect.deleteProperty(window, 'matchMedia');
        }
      }

      scrollSpy.mockClear();
      scrollToRouteHash('#missing-section');
      expect(scrollSpy).not.toHaveBeenCalled();
    } finally {
      target.remove();
      scrollSpy.mockRestore();
    }
  });

  it('should reset scroll to top on non-hash route path changes', async () => {
    const authStore = useAuthStore();
    await authStore.bootstrap();
    await authStore.signInDev();
    const scrollSpy = vi.spyOn(window, 'scrollTo').mockImplementation(() => {});

    try {
      await router.push('/plans');
      scrollSpy.mockClear();
      await router.push('/readiness');
      expect(scrollSpy).toHaveBeenCalledWith({ top: 0 });
    } finally {
      scrollSpy.mockRestore();
    }
  });
});
