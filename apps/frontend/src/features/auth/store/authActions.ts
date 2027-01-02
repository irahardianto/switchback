import type { Ref } from 'vue';
import { ApiProblemError } from '@/lib/apiClient';
import type { AuthApi } from '../api';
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

/** Reactive state container shared across auth store actions. */
export interface AuthStoreState {
  readonly authApi: AuthApi;
  readonly authConfig: Ref<AuthConfig | null>;
  readonly user: Ref<AuthMeResponse | null>;
  readonly settings: Ref<UserSettings | null>;
  readonly toggles: Ref<UserToggles | null>;
  readonly apiKeys: Ref<ApiKeyStatus[]>;
  readonly accessToken: Ref<string | null>;
  readonly initialized: Ref<boolean>;
  readonly loading: Ref<boolean>;
  readonly error: Ref<string | null>;
  pendingRefresh: Promise<string | null> | null;
}

/** Reads the persisted session token from `sessionStorage`, if accessible. */
export function readSessionToken(): string | null {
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

function isAuthRejected(err: unknown): boolean {
  return err instanceof ApiProblemError && (err.status === 401 || err.status === 403);
}

function isUnauthorized(err: unknown): boolean {
  return err instanceof ApiProblemError && err.status === 401;
}

function setToken(state: AuthStoreState, token: string | null): void {
  state.accessToken.value = token;
  writeSessionToken(token);
}

function clearSessionState(state: AuthStoreState): void {
  state.user.value = null;
  state.settings.value = null;
  state.toggles.value = null;
  state.apiKeys.value = [];
  setToken(state, null);
}

async function loadAccountData(state: AuthStoreState): Promise<void> {
  const [meData, settingsData, togglesData, keysData] = await Promise.all([
    state.authApi.getMe(),
    state.authApi.getSettings(),
    state.authApi.getToggles(),
    state.authApi.listApiKeys(),
  ]);
  state.user.value = meData;
  state.settings.value = settingsData;
  state.toggles.value = togglesData;
  state.apiKeys.value = keysData.keys;
}

/** Refreshes the Firebase ID token when running in Firebase auth mode, coalescing concurrent calls. */
export async function refreshAuthToken(
  state: AuthStoreState,
  forceRefresh = true,
): Promise<string | null> {
  if (state.authConfig.value?.auth_mode !== 'firebase' || !state.authApi.getFreshIdToken) {
    return null;
  }
  if (!state.pendingRefresh) {
    state.pendingRefresh = state.authApi
      .getFreshIdToken(forceRefresh)
      .then((fresh) => {
        if (fresh) {
          setToken(state, fresh);
        }
        return fresh;
      })
      .catch(() => null)
      .finally(() => {
        state.pendingRefresh = null;
      });
  }
  return state.pendingRefresh;
}

async function tryReloadAfterRefresh(state: AuthStoreState): Promise<void> {
  const refreshed = await refreshAuthToken(state, true);
  if (!refreshed) {
    clearSessionState(state);
    return;
  }
  try {
    await loadAccountData(state);
  } catch (retryErr: unknown) {
    if (isAuthRejected(retryErr)) {
      clearSessionState(state);
      return;
    }
    throw retryErr;
  }
}

async function restoreSessionIfTokenPresent(state: AuthStoreState): Promise<void> {
  if (!state.accessToken.value) {
    return;
  }
  try {
    await loadAccountData(state);
  } catch (sessionErr: unknown) {
    if (isUnauthorized(sessionErr)) {
      await tryReloadAfterRefresh(state);
      return;
    }
    if (isAuthRejected(sessionErr)) {
      clearSessionState(state);
      return;
    }
    throw sessionErr;
  }
}

/** Loads auth config, refreshes Firebase session when applicable, and hydrates account data. */
export async function bootstrapAuth(state: AuthStoreState): Promise<void> {
  if (state.initialized.value) {
    return;
  }
  state.loading.value = true;
  state.error.value = null;
  try {
    state.authConfig.value = await state.authApi.getAuthConfig();
    if (!state.accessToken.value && state.authConfig.value.auth_mode === 'firebase') {
      await refreshAuthToken(state, false);
    }
    await restoreSessionIfTokenPresent(state);
  } catch (err: unknown) {
    state.error.value = formatAuthError(err);
  } finally {
    state.initialized.value = true;
    state.loading.value = false;
  }
}

/** Signs in with the local development bypass flow and loads account preferences. */
export async function signInDevAccount(state: AuthStoreState): Promise<void> {
  state.loading.value = true;
  state.error.value = null;
  try {
    const result = await state.authApi.devLogin();
    setToken(state, result.access_token);
    state.user.value = result.user;
    const [settingsData, togglesData, keysData] = await Promise.all([
      state.authApi.getSettings(),
      state.authApi.getToggles(),
      state.authApi.listApiKeys(),
    ]);
    state.settings.value = settingsData;
    state.toggles.value = togglesData;
    state.apiKeys.value = keysData.keys;
  } catch (err: unknown) {
    clearSessionState(state);
    state.error.value = formatAuthError(err);
    throw err;
  } finally {
    state.loading.value = false;
  }
}

/** Signs in via Google OAuth and hydrates the authenticated athlete account. */
export async function signInGoogleAccount(state: AuthStoreState): Promise<void> {
  state.loading.value = true;
  state.error.value = null;
  try {
    const idToken = await state.authApi.signInWithGoogle();
    setToken(state, idToken);
    await loadAccountData(state);
  } catch (err: unknown) {
    clearSessionState(state);
    state.error.value = formatAuthError(err);
    throw err;
  } finally {
    state.loading.value = false;
  }
}

/** Signs out from the external provider and clears local session state. */
export async function signOutAccount(state: AuthStoreState): Promise<void> {
  state.loading.value = true;
  state.error.value = null;
  try {
    await state.authApi.signOutExternal();
  } catch (err: unknown) {
    state.error.value = formatAuthError(err);
  } finally {
    clearSessionState(state);
    state.loading.value = false;
  }
}

/** Upserts a provider API key and merges the masked metadata into store state. */
export async function upsertProviderApiKey(
  state: AuthStoreState,
  provider: ProviderId,
  payload: UpsertApiKeyRequest,
): Promise<ApiKeyStatus> {
  const status = await state.authApi.upsertApiKey(provider, payload);
  const idx = state.apiKeys.value.findIndex((entry) => entry.provider === provider);
  state.apiKeys.value =
    idx === -1
      ? [...state.apiKeys.value, status]
      : state.apiKeys.value.map((entry) => (entry.provider === provider ? status : entry));
  return status;
}

/** Deletes a provider API key and resets its masked slot entry in store state. */
export async function deleteProviderApiKey(
  state: AuthStoreState,
  provider: ProviderId,
): Promise<void> {
  await state.authApi.deleteApiKey(provider);
  state.apiKeys.value = state.apiKeys.value.map((entry) =>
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

/** Refreshes the current athlete profile from the API. */
export async function refreshMeProfile(state: AuthStoreState): Promise<AuthMeResponse> {
  const me = await state.authApi.getMe();
  state.user.value = me;
  return me;
}

/** Persists profile updates and updates store state. */
export async function updateMeProfile(
  state: AuthStoreState,
  payload: UpdateProfileRequest,
): Promise<AuthMeResponse> {
  const updated = await state.authApi.updateProfile(payload);
  state.user.value = updated;
  return updated;
}

/** Persists settings updates and updates store state. */
export async function updateMeSettings(
  state: AuthStoreState,
  payload: UpdateSettingsRequest,
): Promise<UserSettings> {
  const updated = await state.authApi.updateSettings(payload);
  state.settings.value = updated;
  return updated;
}

/** Persists toggle updates and updates store state. */
export async function updateMeToggles(
  state: AuthStoreState,
  payload: UpdateTogglesRequest,
): Promise<UserToggles> {
  const updated = await state.authApi.updateToggles(payload);
  state.toggles.value = updated;
  return updated;
}

/** Verifies a provider API key through the API adapter. */
export async function verifyProviderApiKey(
  state: AuthStoreState,
  provider: ProviderId,
): Promise<VerifyApiKeyResponse> {
  return state.authApi.verifyApiKey(provider);
}
