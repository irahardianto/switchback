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

  it('updates profile, settings, toggles, verifies keys, and inserts missing provider key slot', async () => {
    const mockApi = createMockAuthApi();
    const { store } = setupStoreWithApi(mockApi);
    await store.signInDev();

    const updatedProfile = await store.updateProfile({ display_name: 'Trail Runner' });
    expect(updatedProfile.display_name).toBe('Trail Runner');
    expect(store.user?.display_name).toBe('Trail Runner');

    const refreshed = await store.refreshMe();
    expect(refreshed.display_name).toBe('Trail Runner');

    const updatedSettings = await store.updateSettings({ theme_preference: 'dark' });
    expect(updatedSettings.theme_preference).toBe('dark');
    expect(store.settings?.theme_preference).toBe('dark');

    if (!store.toggles) throw new Error('Expected toggles');
    const updatedToggles = await store.updateToggles({
      sports: { ...store.toggles.sports, swimming: false },
      metrics: { ...store.toggles.metrics, steps: true },
    });
    expect(updatedToggles.sports.swimming).toBe(false);

    const verify = await store.verifyApiKey('garmin_personal_api');
    expect(verify.valid).toBe(true);

    store.apiKeys = [];
    await store.upsertApiKey('gemini', { api_key: 'AIzaSyTestKeyValue-1234' });
    expect(store.apiKeys).toHaveLength(1);
  });

  it('handles bootstrap config errors, 403 rejection, missing refresh token, and signOut errors', async () => {
    const api403 = createMockAuthApi();
    window.sessionStorage.setItem('switchback-access-token', 'stale-token');
    vi.spyOn(api403, 'getMe').mockRejectedValue(
      new ApiProblemError({
        status: 403,
        problemType: 'urn:switchback:problem:forbidden',
        title: 'Forbidden',
        detail: 'Blocked',
        instance: '/api/v1/auth/me',
        correlationId: 'corr-403',
      }),
    );
    const forbiddenSetup = setupStoreWithApi(api403);
    await forbiddenSetup.store.bootstrap();
    expect(forbiddenSetup.store.isAuthenticated).toBe(false);

    // 401 with no refreshed token clears session
    const api401 = createMockAuthApi();
    window.sessionStorage.setItem('switchback-access-token', 'stale-token');
    vi.spyOn(api401, 'getAuthConfig').mockResolvedValue({
      auth_mode: 'firebase',
      dev_login_enabled: false,
      firebase_project_id: 'proj',
    });
    api401.getFreshIdToken = () => Promise.resolve(null);
    vi.spyOn(api401, 'getMe').mockRejectedValue(
      new ApiProblemError({
        status: 401,
        problemType: 'urn:switchback:problem:unauthorized',
        title: 'Unauthorized',
        detail: 'Expired',
        instance: '/api/v1/auth/me',
        correlationId: 'corr-401',
      }),
    );
    const expiredSetup = setupStoreWithApi(api401);
    await expiredSetup.store.bootstrap();
    expect(expiredSetup.store.accessToken).toBeNull();

    // 401 where retry after refresh fails with 403 clears session
    const apiRetry403 = createMockAuthApi();
    window.sessionStorage.setItem('switchback-access-token', 'stale-token');
    vi.spyOn(apiRetry403, 'getAuthConfig').mockResolvedValue({
      auth_mode: 'firebase',
      dev_login_enabled: false,
      firebase_project_id: 'proj',
    });
    apiRetry403.getFreshIdToken = () => Promise.resolve('fresh-tok');
    vi.spyOn(apiRetry403, 'getMe')
      .mockRejectedValueOnce(
        new ApiProblemError({
          status: 401,
          problemType: 'urn:switchback:problem:unauthorized',
          title: 'Unauthorized',
          detail: 'Expired',
          instance: '/api/v1/auth/me',
          correlationId: 'corr-401',
        }),
      )
      .mockRejectedValueOnce(
        new ApiProblemError({
          status: 403,
          problemType: 'urn:switchback:problem:forbidden',
          title: 'Forbidden',
          detail: 'Denied',
          instance: '/api/v1/auth/me',
          correlationId: 'corr-403',
        }),
      );
    const retrySetup = setupStoreWithApi(apiRetry403);
    await retrySetup.store.bootstrap();
    expect(retrySetup.store.isAuthenticated).toBe(false);

    // signOut clears local state even when external signOut throws
    const apiSignOutErr = createMockAuthApi();
    vi.spyOn(apiSignOutErr, 'signOutExternal').mockRejectedValueOnce('unknown error');
    const signOutSetup = setupStoreWithApi(apiSignOutErr);
    await signOutSetup.store.signInDev();
    await signOutSetup.store.signOut();
    expect(signOutSetup.store.isAuthenticated).toBe(false);
    expect(signOutSetup.store.error).toBe('Authentication failed. Please try again.');
  });

  it('coalesces concurrent Firebase token refreshes and recovers from refresh errors', async () => {
    const mockApi = createMockAuthApi();
    vi.spyOn(mockApi, 'getAuthConfig').mockResolvedValue({
      auth_mode: 'firebase',
      dev_login_enabled: false,
      firebase_project_id: 'proj',
    });
    let resolveToken: ((val: string | null) => void) | undefined;
    const getFreshIdToken = vi.fn(
      () =>
        new Promise<string | null>((resolve) => {
          resolveToken = resolve;
        }),
    );
    mockApi.getFreshIdToken = getFreshIdToken;

    const { store } = setupStoreWithApi(mockApi);
    const bootPromise = store.bootstrap();
    await Promise.resolve();
    const secondRefresh = store.refreshAccessToken(false);
    resolveToken?.('coalesced-token');
    await Promise.all([bootPromise, secondRefresh]);
    expect(getFreshIdToken).toHaveBeenCalledTimes(1);
    expect(store.accessToken).toBe('coalesced-token');

    mockApi.getFreshIdToken = () => Promise.reject(new Error('Network down'));
    await expect(store.refreshAccessToken(true)).resolves.toBeNull();
  });
});
