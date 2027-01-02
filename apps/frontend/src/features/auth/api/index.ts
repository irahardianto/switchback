import type { InjectionKey } from 'vue';
import type { ApiClient } from '@/lib/apiClient';
import type {
  ApiKeysResponse,
  ApiKeyStatus,
  AuthConfig,
  AuthMeResponse,
  DevLoginResponse,
  ProviderId,
  UpdateProfileRequest,
  UpdateSettingsRequest,
  UpdateTogglesRequest,
  UpsertApiKeyRequest,
  UserSettings,
  UserToggles,
  VerifyApiKeyResponse,
} from '../types';
import { createBackendAuthApi } from './backend';
import { createMockAuthApi } from './mock';

/** Abstract authentication, profile, settings, toggles, and BYOK API contract. */
export interface AuthApi {
  getAuthConfig(): Promise<AuthConfig>;
  devLogin(): Promise<DevLoginResponse>;
  signInWithGoogle(): Promise<string>;
  getFreshIdToken?(forceRefresh?: boolean): Promise<string | null>;
  signOutExternal(): Promise<void>;
  getMe(): Promise<AuthMeResponse>;
  updateProfile(payload: UpdateProfileRequest): Promise<AuthMeResponse>;
  getSettings(): Promise<UserSettings>;
  updateSettings(payload: UpdateSettingsRequest): Promise<UserSettings>;
  getToggles(): Promise<UserToggles>;
  updateToggles(payload: UpdateTogglesRequest): Promise<UserToggles>;
  listApiKeys(): Promise<ApiKeysResponse>;
  upsertApiKey(provider: ProviderId, payload: UpsertApiKeyRequest): Promise<ApiKeyStatus>;
  deleteApiKey(provider: ProviderId): Promise<void>;
  verifyApiKey(provider: ProviderId): Promise<VerifyApiKeyResponse>;
}

/** Vue dependency injection key for `AuthApi`. */
export const AUTH_API_KEY: InjectionKey<AuthApi> = Symbol('switchback:auth-api');

/**
 * Creates the configured `AuthApi` implementation based on `VITE_API_MODE`.
 *
 * @param mode - `'backend'` for live REST/Firebase or `'mock'` for seeded in-memory data.
 * @param client - Shared `ApiClient` instance used by the backend adapter.
 */
export function createAuthApi(mode: 'backend' | 'mock', client: ApiClient): AuthApi {
  if (mode === 'mock') {
    return createMockAuthApi();
  }
  return createBackendAuthApi(client);
}
