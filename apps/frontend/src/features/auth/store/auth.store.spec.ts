import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { createApp } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import { AUTH_API_KEY } from '../api';
import type { AuthApi } from '../api';
import { createMockAuthApi } from '../api/mock';
import { useAuthStore } from './auth.store';

const DummyRoot = { template: '<div />' };

function setupStoreWithApi(api: AuthApi) {
  const pinia = createPinia();
  setActivePinia(pinia);
  const app = createApp(DummyRoot);
  app.use(pinia);
  app.provide(AUTH_API_KEY, api);
  const store = app.runWithContext(() => useAuthStore());
  return { store, app };
}

describe('useAuthStore', () => {
  beforeEach(() => {
    window.sessionStorage.clear();
  });

  afterEach(() => {
    window.sessionStorage.clear();
  });

  it('throws a clear error when AUTH_API_KEY is not provided', () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    const app = createApp(DummyRoot);
    app.use(pinia);

    expect(() => app.runWithContext(() => useAuthStore())).toThrow(/AUTH_API_KEY not provided/);
  });

  it('bootstraps config, performs dev sign-in, and loads masked account state', async () => {
    const mockApi = createMockAuthApi();
    const { store } = setupStoreWithApi(mockApi);

    await store.bootstrap();
    expect(store.initialized).toBe(true);
    expect(store.isAuthenticated).toBe(false);
    expect(store.devLoginAvailable).toBe(true);

    await store.signInDev();
    expect(store.isAuthenticated).toBe(true);
    expect(store.user?.display_name).toBe('Alex Mercer');
    expect(store.accessToken).toBe('dev-local-token');
    expect(store.apiKeys).toHaveLength(4);
    expect(store.apiKeys[0]?.masked_suffix).toBe('9f2A');
  });

  it('upserts and deletes masked BYOK key metadata without storing plaintext', async () => {
    const mockApi = createMockAuthApi();
    const { store } = setupStoreWithApi(mockApi);
    await store.signInDev();

    const plaintext = 'sk-or-v1-super-secret-value-8877';
    const updated = await store.upsertApiKey('openrouter', {
      api_key: plaintext,
      label: 'Fallback Key',
    });

    expect(updated.configured).toBe(true);
    expect(updated.masked_suffix).toBe('8877');
    expect(JSON.stringify(store.apiKeys)).not.toContain(plaintext);

    await store.deleteApiKey('openrouter');
    const slot = store.apiKeys.find((entry) => entry.provider === 'openrouter');
    expect(slot?.configured).toBe(false);
    expect(slot?.masked_suffix).toBeNull();
  });

  it('clears session and surfaces allowlist message on 403 error', async () => {
    const mockApi = createMockAuthApi();
    vi.spyOn(mockApi, 'signInWithGoogle').mockResolvedValue('bad-token');
    vi.spyOn(mockApi, 'getMe').mockRejectedValue(
      new ApiProblemError({
        status: 403,
        problemType: 'urn:switchback:problem:forbidden',
        title: 'Forbidden',
        detail: 'Not allowlisted',
        instance: '/api/v1/auth/me',
        correlationId: 'corr-403',
      }),
    );

    const { store } = setupStoreWithApi(mockApi);
    await expect(store.signInWithGoogle()).rejects.toBeInstanceOf(ApiProblemError);
    expect(store.isAuthenticated).toBe(false);
    expect(store.accessToken).toBeNull();
    expect(store.error).toContain('invite allowlist');
  });

  it('clears session on signOut', async () => {
    const mockApi = createMockAuthApi();
    const { store } = setupStoreWithApi(mockApi);
    await store.signInDev();
    expect(store.isAuthenticated).toBe(true);

    await store.signOut();
    expect(store.isAuthenticated).toBe(false);
    expect(store.user).toBeNull();
    expect(store.accessToken).toBeNull();
    expect(window.sessionStorage.getItem('switchback-access-token')).toBeNull();
  });

  it('recovers an expired Firebase session during bootstrap via getFreshIdToken', async () => {
    window.sessionStorage.setItem('switchback-access-token', 'expired-token');
    const mockApi = createMockAuthApi();
    vi.spyOn(mockApi, 'getAuthConfig').mockResolvedValue({
      auth_mode: 'firebase',
      dev_login_enabled: false,
      firebase_project_id: 'demo-switchback',
    });
    const getFreshIdToken = vi.fn<(forceRefresh?: boolean) => Promise<string | null>>(() =>
      Promise.resolve('refreshed-firebase-token'),
    );
    mockApi.getFreshIdToken = getFreshIdToken;

    const getMeSpy = vi.spyOn(mockApi, 'getMe');
    getMeSpy.mockRejectedValueOnce(
      new ApiProblemError({
        status: 401,
        problemType: 'urn:switchback:problem:unauthorized',
        title: 'Unauthorized',
        detail: 'Expired token',
        instance: '/api/v1/auth/me',
        correlationId: 'corr-401',
      }),
    );

    const { store } = setupStoreWithApi(mockApi);
    await store.bootstrap();

    expect(getFreshIdToken).toHaveBeenCalledWith(true);
    expect(store.isAuthenticated).toBe(true);
    expect(store.accessToken).toBe('refreshed-firebase-token');
  });
});
