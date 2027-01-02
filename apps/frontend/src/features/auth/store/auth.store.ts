import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { env } from '@/lib/env';
import { AUTH_API_KEY } from '../api';
import type {
  ApiKeyStatus,
  AuthConfig,
  AuthMeResponse,
  ProviderId,
  UpdateProfileRequest,
  UpdateSettingsRequest,
  UpdateTogglesRequest,
  UpsertApiKeyRequest,
  UserSettings,
  UserToggles,
} from '../types';
import {
  bootstrapAuth,
  deleteProviderApiKey,
  readSessionToken,
  refreshAuthToken,
  refreshMeProfile,
  signInDevAccount,
  signInGoogleAccount,
  signOutAccount,
  updateMeProfile,
  updateMeSettings,
  updateMeToggles,
  upsertProviderApiKey,
  verifyProviderApiKey,
} from './authActions';
import type { AuthStoreState } from './authActions';

/** Pinia Setup Store managing auth session, profile, settings, toggles, and masked BYOK metadata. */
export const useAuthStore = defineStore('auth', () => {
  const api = inject(AUTH_API_KEY);
  if (!api) {
    throw new Error(
      '[AuthStore] AUTH_API_KEY not provided — call app.provide(AUTH_API_KEY, ...) before accessing store.',
    );
  }

  const authConfig = ref<AuthConfig | null>(null);
  const user = ref<AuthMeResponse | null>(null);
  const settings = ref<UserSettings | null>(null);
  const toggles = ref<UserToggles | null>(null);
  const apiKeys = ref<ApiKeyStatus[]>([]);
  const accessToken = ref<string | null>(readSessionToken());
  const initialized = ref(false);
  const loading = ref(false);
  const error = ref<string | null>(null);

  const state: AuthStoreState = {
    authApi: api,
    authConfig,
    user,
    settings,
    toggles,
    apiKeys,
    accessToken,
    initialized,
    loading,
    error,
    pendingRefresh: null,
  };

  const isAuthenticated = computed(() => user.value !== null && accessToken.value !== null);
  const devLoginAvailable = computed(
    () => Boolean(authConfig.value?.dev_login_enabled) || env.VITE_API_MODE === 'mock',
  );
  const firebaseAuthAvailable = computed(() => authConfig.value?.auth_mode === 'firebase');

  return {
    authConfig,
    user,
    settings,
    toggles,
    apiKeys,
    accessToken,
    initialized,
    loading,
    error,
    isAuthenticated,
    devLoginAvailable,
    firebaseAuthAvailable,
    bootstrap: () => bootstrapAuth(state),
    refreshAccessToken: (forceRefresh = true) => refreshAuthToken(state, forceRefresh),
    signInDev: () => signInDevAccount(state),
    signInWithGoogle: () => signInGoogleAccount(state),
    signOut: () => signOutAccount(state),
    refreshMe: () => refreshMeProfile(state),
    updateProfile: (payload: UpdateProfileRequest) => updateMeProfile(state, payload),
    updateSettings: (payload: UpdateSettingsRequest) => updateMeSettings(state, payload),
    updateToggles: (payload: UpdateTogglesRequest) => updateMeToggles(state, payload),
    upsertApiKey: (provider: ProviderId, payload: UpsertApiKeyRequest) =>
      upsertProviderApiKey(state, provider, payload),
    deleteApiKey: (provider: ProviderId) => deleteProviderApiKey(state, provider),
    verifyApiKey: (provider: ProviderId) => verifyProviderApiKey(state, provider),
  };
});
