import { computed, inject, ref } from 'vue';
import { defineStore } from 'pinia';
import { ApiProblemError } from '@/lib/apiClient';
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
  VerifyApiKeyResponse,
} from '../types';

const SESSION_TOKEN_KEY = 'switchback-access-token';

function readSessionToken(): string | null {
  try {
    return typeof window !== 'undefined' ? window.sessionStorage.getItem(SESSION_TOKEN_KEY) : null;
  } catch {
    return null;
  }
}

function writeSessionToken(token: string | null): void {
  try {
    if (typeof window === 'undefined') return;
    if (token) {
      window.sessionStorage.setItem(SESSION_TOKEN_KEY, token);
    } else {
      window.sessionStorage.removeItem(SESSION_TOKEN_KEY);
    }
  } catch {
    // Ignore storage access errors in locked-down browsers.
  }
}

function formatAuthError(err: unknown): string {
  if (err instanceof ApiProblemError) {
    if (err.status === 403) {
      return "This email isn't on the invite allowlist. Contact the Switchback owner to request access.";
    }
    return err.detail || err.title;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return 'Authentication failed. Please try again.';
}

/** Pinia Setup Store managing auth session, profile, settings, toggles, and masked BYOK metadata. */
export const useAuthStore = defineStore('auth', () => {
  const api = inject(AUTH_API_KEY);
  if (!api) {
    throw new Error(
      '[AuthStore] AUTH_API_KEY not provided — call app.provide(AUTH_API_KEY, ...) before accessing store.',
    );
  }
  const authApi = api;

  const authConfig = ref<AuthConfig | null>(null);
  const user = ref<AuthMeResponse | null>(null);
  const settings = ref<UserSettings | null>(null);
  const toggles = ref<UserToggles | null>(null);
  const apiKeys = ref<ApiKeyStatus[]>([]);
  const accessToken = ref<string | null>(readSessionToken());
  const initialized = ref(false);
  const loading = ref(false);
  const error = ref<string | null>(null);

  const isAuthenticated = computed(() => user.value !== null && accessToken.value !== null);
  const devLoginAvailable = computed(
    () => Boolean(authConfig.value?.dev_login_enabled) || env.VITE_API_MODE === 'mock',
  );
  const firebaseAuthAvailable = computed(() => authConfig.value?.auth_mode === 'firebase');

  function setToken(token: string | null): void {
    accessToken.value = token;
    writeSessionToken(token);
  }

  function clearSessionState(): void {
    user.value = null;
    settings.value = null;
    toggles.value = null;
    apiKeys.value = [];
    setToken(null);
  }

  async function loadAccountData(): Promise<void> {
    const [meData, settingsData, togglesData, keysData] = await Promise.all([
      authApi.getMe(),
      authApi.getSettings(),
      authApi.getToggles(),
      authApi.listApiKeys(),
    ]);
    user.value = meData;
    settings.value = settingsData;
    toggles.value = togglesData;
    apiKeys.value = keysData.keys;
  }

  let pendingRefresh: Promise<string | null> | null = null;

  async function refreshAccessToken(forceRefresh = true): Promise<string | null> {
    if (authConfig.value?.auth_mode !== 'firebase' || !authApi.getFreshIdToken) {
      return null;
    }
    if (!pendingRefresh) {
      pendingRefresh = authApi
        .getFreshIdToken(forceRefresh)
        .then((fresh) => {
          if (fresh) {
            setToken(fresh);
          }
          return fresh;
        })
        .catch(() => null)
        .finally(() => {
          pendingRefresh = null;
        });
    }
    return pendingRefresh;
  }

  async function bootstrap(): Promise<void> {
    if (initialized.value) {
      return;
    }
    loading.value = true;
    error.value = null;
    try {
      authConfig.value = await authApi.getAuthConfig();
      if (!accessToken.value && authConfig.value.auth_mode === 'firebase') {
        await refreshAccessToken(false);
      }
      if (accessToken.value) {
        try {
          await loadAccountData();
        } catch (sessionErr: unknown) {
          if (sessionErr instanceof ApiProblemError && sessionErr.status === 401) {
            const refreshed = await refreshAccessToken(true);
            if (refreshed) {
              try {
                await loadAccountData();
                return;
              } catch (retryErr: unknown) {
                if (
                  retryErr instanceof ApiProblemError &&
                  (retryErr.status === 401 || retryErr.status === 403)
                ) {
                  clearSessionState();
                  return;
                }
                throw retryErr;
              }
            }
            clearSessionState();
          } else if (sessionErr instanceof ApiProblemError && sessionErr.status === 403) {
            clearSessionState();
          } else {
            throw sessionErr;
          }
        }
      }
    } catch (err: unknown) {
      error.value = formatAuthError(err);
    } finally {
      initialized.value = true;
      loading.value = false;
    }
  }

  async function signInDev(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      const result = await authApi.devLogin();
      setToken(result.access_token);
      user.value = result.user;
      const [settingsData, togglesData, keysData] = await Promise.all([
        authApi.getSettings(),
        authApi.getToggles(),
        authApi.listApiKeys(),
      ]);
      settings.value = settingsData;
      toggles.value = togglesData;
      apiKeys.value = keysData.keys;
    } catch (err: unknown) {
      clearSessionState();
      error.value = formatAuthError(err);
      throw err;
    } finally {
      loading.value = false;
    }
  }

  async function signInWithGoogle(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      const idToken = await authApi.signInWithGoogle();
      setToken(idToken);
      await loadAccountData();
    } catch (err: unknown) {
      clearSessionState();
      error.value = formatAuthError(err);
      throw err;
    } finally {
      loading.value = false;
    }
  }

  async function signOut(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      await authApi.signOutExternal();
    } catch (err: unknown) {
      error.value = formatAuthError(err);
    } finally {
      clearSessionState();
      loading.value = false;
    }
  }

  async function refreshMe(): Promise<AuthMeResponse> {
    const me = await authApi.getMe();
    user.value = me;
    return me;
  }

  async function updateProfile(payload: UpdateProfileRequest): Promise<AuthMeResponse> {
    const updated = await authApi.updateProfile(payload);
    user.value = updated;
    return updated;
  }

  async function updateSettings(payload: UpdateSettingsRequest): Promise<UserSettings> {
    const updated = await authApi.updateSettings(payload);
    settings.value = updated;
    return updated;
  }

  async function updateToggles(payload: UpdateTogglesRequest): Promise<UserToggles> {
    const updated = await authApi.updateToggles(payload);
    toggles.value = updated;
    return updated;
  }

  async function upsertApiKey(
    provider: ProviderId,
    payload: UpsertApiKeyRequest,
  ): Promise<ApiKeyStatus> {
    const status = await authApi.upsertApiKey(provider, payload);
    const idx = apiKeys.value.findIndex((entry) => entry.provider === provider);
    if (idx === -1) {
      apiKeys.value = [...apiKeys.value, status];
    } else {
      apiKeys.value = apiKeys.value.map((entry) => (entry.provider === provider ? status : entry));
    }
    return status;
  }

  async function deleteApiKey(provider: ProviderId): Promise<void> {
    await authApi.deleteApiKey(provider);
    apiKeys.value = apiKeys.value.map((entry) =>
      entry.provider === provider
        ? {
            provider,
            configured: false,
            masked_suffix: null,
            label: null,
            region: null,
            updated_at: null,
          }
        : entry,
    );
  }

  async function verifyApiKey(provider: ProviderId): Promise<VerifyApiKeyResponse> {
    return authApi.verifyApiKey(provider);
  }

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
    bootstrap,
    refreshAccessToken,
    signInDev,
    signInWithGoogle,
    signOut,
    refreshMe,
    updateProfile,
    updateSettings,
    updateToggles,
    upsertApiKey,
    deleteApiKey,
    verifyApiKey,
  };
});
