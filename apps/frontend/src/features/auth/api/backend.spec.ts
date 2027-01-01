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
    await api.signOutExternal();
    expect(signOut).toHaveBeenCalledTimes(1);
  });
});
