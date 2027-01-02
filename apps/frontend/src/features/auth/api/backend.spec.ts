import { describe, expect, it, vi } from 'vitest';
import type { ApiClient, RequestOptions } from '@/lib/apiClient';
import { createBackendAuthApi } from './backend';
import type { FirebaseAuthGateway } from './backend';

function createStubClient() {
  const get = vi.fn<(path: string, options?: RequestOptions) => Promise<unknown>>();
  const post =
    vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const put = vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const patch =
    vi.fn<(path: string, body?: unknown, options?: RequestOptions) => Promise<unknown>>();
  const del = vi
    .fn<(path: string, options?: RequestOptions) => Promise<void>>()
    .mockResolvedValue(undefined);
  const postForm =
    vi.fn<(path: string, formData: FormData, options?: RequestOptions) => Promise<unknown>>();
  const openStream = vi.fn<ApiClient['openStream']>();

  const client: ApiClient = {
    get: <T>(path: string, options?: RequestOptions) =>
      (options !== undefined ? get(path, options) : get(path)) as Promise<T>,
    post: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? post(path, body, options) : post(path, body)) as Promise<T>,
    put: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? put(path, body, options) : put(path, body)) as Promise<T>,
    patch: <T>(path: string, body?: unknown, options?: RequestOptions) =>
      (options !== undefined ? patch(path, body, options) : patch(path, body)) as Promise<T>,
    delete: (path: string, options?: RequestOptions) =>
      options !== undefined ? del(path, options) : del(path),
    postForm: <T>(path: string, formData: FormData, options?: RequestOptions) =>
      (options !== undefined
        ? postForm(path, formData, options)
        : postForm(path, formData)) as Promise<T>,
    openStream: (path: string, body: unknown, options?: RequestOptions) =>
      options !== undefined ? openStream(path, body, options) : openStream(path, body),
  };

  return { client, get, post, put, patch, del, postForm, openStream };
}

function createStubFirebase() {
  const signInWithGoogle = vi
    .fn<FirebaseAuthGateway['signInWithGoogle']>()
    .mockResolvedValue('firebase-jwt-token');
  const signOut = vi.fn<FirebaseAuthGateway['signOut']>().mockResolvedValue(undefined);
  const gateway: FirebaseAuthGateway = {
    signInWithGoogle: () => signInWithGoogle(),
    signOut: () => signOut(),
  };
  return { gateway, signInWithGoogle, signOut };
}

describe('createBackendAuthApi', () => {
  it('parses auth config and skips Authorization header', async () => {
    const { client, get } = createStubClient();
    const { gateway } = createStubFirebase();
    get.mockResolvedValue({
      auth_mode: 'dev_bypass',
      dev_login_enabled: true,
      firebase_project_id: null,
    });
    const api = createBackendAuthApi(client, gateway);

    const config = await api.getAuthConfig();
    expect(config).toEqual({
      auth_mode: 'dev_bypass',
      dev_login_enabled: true,
      firebase_project_id: null,
    });
    expect(get).toHaveBeenCalledWith('/api/v1/auth/config', { skipAuth: true });
  });

  it('rejects malformed auth config payloads via Zod boundary validation', async () => {
    const { client, get } = createStubClient();
    const { gateway } = createStubFirebase();
    get.mockResolvedValue({ auth_mode: 'unknown_mode' });
    const api = createBackendAuthApi(client, gateway);

    await expect(api.getAuthConfig()).rejects.toThrow();
  });

  it('validates and upserts BYOK API keys returning masked metadata only', async () => {
    const { client, put } = createStubClient();
    const { gateway } = createStubFirebase();
    put.mockResolvedValue({
      provider: 'gemini',
      configured: true,
      masked_suffix: 'a9X1',
      label: 'Primary',
      region: null,
      updated_at: '2026-12-31T08:00:00Z',
    });
    const api = createBackendAuthApi(client, gateway);

    const status = await api.upsertApiKey('gemini', {
      api_key: '  AIzaSySecretKeyValue-a9X1  ',
      label: 'Primary',
    });
    expect(status.masked_suffix).toBe('a9X1');
    expect(put).toHaveBeenCalledWith('/api/v1/auth/api-keys/gemini', {
      api_key: 'AIzaSySecretKeyValue-a9X1',
      label: 'Primary',
    });
  });

  it('rejects too-short API keys before making a network call', async () => {
    const { client, put } = createStubClient();
    const { gateway } = createStubFirebase();
    const api = createBackendAuthApi(client, gateway);

    await expect(api.upsertApiKey('openrouter', { api_key: 'short' })).rejects.toThrow(
      /at least 12 characters/i,
    );
    expect(put).not.toHaveBeenCalled();
  });

  it('delegates Google Sign-In and sign-out to Firebase gateway', async () => {
    const { client } = createStubClient();
    const { gateway, signOut } = createStubFirebase();
    const api = createBackendAuthApi(client, gateway);

    await expect(api.signInWithGoogle()).resolves.toBe('firebase-jwt-token');
    await expect(api.getFreshIdToken?.()).resolves.toBeNull();
    await api.signOutExternal();
    expect(signOut).toHaveBeenCalledTimes(1);
  });

  it('delegates getFreshIdToken when gateway implements it and covers all account endpoints', async () => {
    const { client, get, post, patch, put, del } = createStubClient();
    const getFreshIdToken = vi
      .fn<(forceRefresh?: boolean) => Promise<string | null>>()
      .mockResolvedValue('fresh-jwt');
    const gateway: FirebaseAuthGateway = {
      signInWithGoogle: () => Promise.resolve('id-token'),
      getFreshIdToken,
      signOut: () => Promise.resolve(),
    };
    const api = createBackendAuthApi(client, gateway);

    const mockUser = {
      uid: 'u-1',
      email: 'a@example.com',
      display_name: 'Alex',
      photo_url: null,
      timezone: 'UTC',
      units: 'metric',
      date_of_birth: null,
      height_cm: null,
      sex: null,
      primary_sports: ['running'],
      auth_mode: 'dev_bypass',
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    };
    const mockSettings = {
      morning_sync_time: '04:00',
      evening_sync_time: '20:00',
      auto_sync_enabled: true,
      garmin_region: 'global',
      llm_provider_preference: 'auto',
      llm_model: null,
      theme_preference: 'dark',
      coach_persona: 'pragmatic_alpine',
      recovery_sensitivity: 'balanced',
      updated_at: '2026-01-01T00:00:00Z',
    };
    const mockToggles = {
      sports: {
        running: true,
        cycling: false,
        swimming: false,
        triathlon: false,
        strength: true,
        other: false,
      },
      metrics: {
        sleep: true,
        hrv: true,
        resting_hr: true,
        body_battery: true,
        stress: true,
        spo2: false,
        vo2_max: true,
        hr_zones: true,
        weight: false,
        strength_load: true,
        steps: false,
        hydration: false,
      },
      updated_at: '2026-01-01T00:00:00Z',
    };

    post
      .mockResolvedValueOnce({
        access_token: 'tok',
        token_type: 'Bearer',
        expires_in: 3600,
        user: mockUser,
      })
      .mockResolvedValueOnce({
        provider: 'gemini',
        valid: true,
        checked_at: '2026-01-01T00:00:00Z',
        mode: 'live',
        message: 'Verified',
      });
    get
      .mockResolvedValueOnce(mockUser)
      .mockResolvedValueOnce(mockSettings)
      .mockResolvedValueOnce(mockToggles)
      .mockResolvedValueOnce({ keys: [] });
    patch.mockResolvedValueOnce(mockUser).mockResolvedValueOnce(mockSettings);
    put.mockResolvedValueOnce(mockToggles);

    await expect(api.getFreshIdToken?.(true)).resolves.toBe('fresh-jwt');
    expect(getFreshIdToken).toHaveBeenCalledWith(true);

    await expect(api.devLogin()).resolves.toMatchObject({ access_token: 'tok' });
    await expect(api.getMe()).resolves.toMatchObject({ uid: 'u-1' });
    await expect(api.updateProfile({ display_name: 'Alex M' })).resolves.toMatchObject({
      uid: 'u-1',
    });
    await expect(api.getSettings()).resolves.toMatchObject({ theme_preference: 'dark' });
    await expect(api.updateSettings({ theme_preference: 'dark' })).resolves.toMatchObject({
      theme_preference: 'dark',
    });
    await expect(api.getToggles()).resolves.toMatchObject({ updated_at: '2026-01-01T00:00:00Z' });
    await expect(
      api.updateToggles({ sports: mockToggles.sports, metrics: mockToggles.metrics }),
    ).resolves.toMatchObject({ updated_at: '2026-01-01T00:00:00Z' });
    await expect(api.listApiKeys()).resolves.toEqual({ keys: [] });
    await api.deleteApiKey('gemini');
    expect(del).toHaveBeenCalledWith('/api/v1/auth/api-keys/gemini');
    await expect(api.verifyApiKey('gemini')).resolves.toMatchObject({ valid: true });
  });
});

describe('DefaultFirebaseAuthGateway', () => {
  it('should short-circuit getFreshIdToken and signOut when Firebase env is absent', async () => {
    vi.resetModules();
    vi.doMock('@/lib/env', () => ({
      env: {
        VITE_FIREBASE_API_KEY: '',
        VITE_FIREBASE_AUTH_DOMAIN: '',
        VITE_FIREBASE_PROJECT_ID: '',
        VITE_FIREBASE_APP_ID: '',
        VITE_FIREBASE_AUTH_EMULATOR_HOST: '',
      },
    }));
    const { createBackendAuthApi: loadApi } = await import('./backend');
    const { client } = createStubClient();
    const api = loadApi(client);

    await expect(api.getFreshIdToken?.()).resolves.toBeNull();
    await expect(api.signOutExternal()).resolves.toBeUndefined();
    await expect(api.signInWithGoogle()).rejects.toThrow(/Firebase configuration is incomplete/);
    vi.doUnmock('@/lib/env');
  });

  it('should initialize Firebase auth, connect emulator, sign in, refresh token, and sign out', async () => {
    vi.resetModules();
    const getIdToken = vi.fn().mockResolvedValue('mock-id-token');
    const authStateReady = vi.fn().mockResolvedValue(undefined);
    const mockAuth: {
      authStateReady: () => Promise<void>;
      currentUser: { getIdToken: (force?: boolean) => Promise<string> } | null;
    } = {
      authStateReady,
      currentUser: { getIdToken },
    };
    const initializeApp = vi.fn(() => ({ name: '[DEFAULT]' }));
    const getApps = vi.fn(() => []);
    const getApp = vi.fn(() => ({ name: '[DEFAULT]' }));
    const initializeAuth = vi.fn(() => mockAuth);
    const getAuth = vi.fn(() => mockAuth);
    const connectAuthEmulator = vi.fn();
    const signInWithPopup = vi.fn().mockResolvedValue({ user: { getIdToken } });
    const signOut = vi.fn().mockResolvedValue(undefined);
    const setCustomParameters = vi.fn();
    class MockGoogleAuthProvider {
      setCustomParameters = setCustomParameters;
    }

    vi.doMock('@/lib/env', () => ({
      env: {
        VITE_FIREBASE_API_KEY: 'api-key',
        VITE_FIREBASE_AUTH_DOMAIN: 'example.firebaseapp.com',
        VITE_FIREBASE_PROJECT_ID: 'proj-1',
        VITE_FIREBASE_APP_ID: 'app-1',
        VITE_FIREBASE_AUTH_EMULATOR_HOST: '127.0.0.1:9099',
      },
    }));
    vi.doMock('firebase/app', () => ({ getApp, getApps, initializeApp }));
    vi.doMock('firebase/auth', () => ({
      GoogleAuthProvider: MockGoogleAuthProvider,
      browserLocalPersistence: {},
      browserPopupRedirectResolver: {},
      browserSessionPersistence: {},
      connectAuthEmulator,
      getAuth,
      inMemoryPersistence: {},
      initializeAuth,
      signInWithPopup,
      signOut,
    }));

    const { createBackendAuthApi: loadApi } = await import('./backend');
    const { client } = createStubClient();
    const api = loadApi(client);

    await expect(api.signInWithGoogle()).resolves.toBe('mock-id-token');
    expect(initializeApp).toHaveBeenCalledTimes(1);
    expect(connectAuthEmulator).toHaveBeenCalledWith(mockAuth, 'http://127.0.0.1:9099', {
      disableWarnings: true,
    });
    expect(setCustomParameters).toHaveBeenCalledWith({ prompt: 'select_account' });

    await expect(api.getFreshIdToken?.(true)).resolves.toBe('mock-id-token');
    expect(getIdToken).toHaveBeenCalledWith(true);

    mockAuth.currentUser = null;
    await expect(api.getFreshIdToken?.(false)).resolves.toBeNull();

    await api.signOutExternal();
    expect(signOut).toHaveBeenCalledWith(mockAuth);

    vi.doUnmock('@/lib/env');
    vi.doUnmock('firebase/app');
    vi.doUnmock('firebase/auth');
  });

  it('should fall back to getAuth when initializeAuth throws and reuse existing Firebase app', async () => {
    vi.resetModules();
    const mockAuth = { authStateReady: vi.fn().mockResolvedValue(undefined), currentUser: null };
    const getApp = vi.fn(() => ({ name: '[DEFAULT]' }));
    const getApps = vi.fn(() => [{ name: '[DEFAULT]' }]);
    const initializeApp = vi.fn();
    const initializeAuth = vi.fn(() => {
      throw new Error('Already initialized');
    });
    const getAuth = vi.fn(() => mockAuth);
    const connectAuthEmulator = vi.fn();

    vi.doMock('@/lib/env', () => ({
      env: {
        VITE_FIREBASE_API_KEY: 'api-key',
        VITE_FIREBASE_AUTH_DOMAIN: 'example.firebaseapp.com',
        VITE_FIREBASE_PROJECT_ID: 'proj-1',
        VITE_FIREBASE_APP_ID: 'app-1',
        VITE_FIREBASE_AUTH_EMULATOR_HOST: 'http://localhost:9099',
      },
    }));
    vi.doMock('firebase/app', () => ({ getApp, getApps, initializeApp }));
    vi.doMock('firebase/auth', () => ({
      GoogleAuthProvider: class {
        setCustomParameters = vi.fn();
      },
      browserLocalPersistence: {},
      browserPopupRedirectResolver: {},
      browserSessionPersistence: {},
      connectAuthEmulator,
      getAuth,
      inMemoryPersistence: {},
      initializeAuth,
      signInWithPopup: vi.fn(),
      signOut: vi.fn().mockResolvedValue(undefined),
    }));

    const { createBackendAuthApi: loadApi } = await import('./backend');
    const { client } = createStubClient();
    const api = loadApi(client);

    await expect(api.getFreshIdToken?.()).resolves.toBeNull();
    expect(getApp).toHaveBeenCalledTimes(1);
    expect(initializeApp).not.toHaveBeenCalled();
    expect(getAuth).toHaveBeenCalledTimes(1);
    expect(connectAuthEmulator).toHaveBeenCalledWith(mockAuth, 'http://localhost:9099', {
      disableWarnings: true,
    });

    vi.doUnmock('@/lib/env');
    vi.doUnmock('firebase/app');
    vi.doUnmock('firebase/auth');
  });
});
