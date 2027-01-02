import type { Auth } from 'firebase/auth';
import type { ApiClient } from '@/lib/apiClient';
import { env } from '@/lib/env';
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
import {
  ApiKeysResponseSchema,
  ApiKeyStatusSchema,
  AuthConfigSchema,
  AuthMeResponseSchema,
  DevLoginResponseSchema,
  UpdateProfileRequestSchema,
  UpdateSettingsRequestSchema,
  UpdateTogglesRequestSchema,
  UpsertApiKeyRequestSchema,
  UserSettingsSchema,
  UserTogglesSchema,
  VerifyApiKeyResponseSchema,
} from '../types';
import type { AuthApi } from './index';

/** Optional injectable Firebase Auth gateway so unit tests never contact Firebase servers. */
export interface FirebaseAuthGateway {
  signInWithGoogle(): Promise<string>;
  getFreshIdToken?(forceRefresh?: boolean): Promise<string | null>;
  signOut(): Promise<void>;
}

let cachedAuthPromise: Promise<Auth> | null = null;
let emulatorConnected = false;

async function getFirebaseAuthInstance(): Promise<Auth> {
  if (cachedAuthPromise) {
    return cachedAuthPromise;
  }

  const apiKey = env.VITE_FIREBASE_API_KEY;
  const authDomain = env.VITE_FIREBASE_AUTH_DOMAIN;
  const projectId = env.VITE_FIREBASE_PROJECT_ID;
  const appId = env.VITE_FIREBASE_APP_ID;

  if (!apiKey || !authDomain || !projectId || !appId) {
    throw new Error(
      'Firebase configuration is incomplete. Set VITE_FIREBASE_* environment variables.',
    );
  }

  cachedAuthPromise = (async () => {
    const [
      { getApp, getApps, initializeApp },
      {
        browserLocalPersistence,
        browserPopupRedirectResolver,
        browserSessionPersistence,
        connectAuthEmulator,
        getAuth,
        inMemoryPersistence,
        initializeAuth,
      },
    ] = await Promise.all([import('firebase/app'), import('firebase/auth')]);

    const app =
      getApps().length > 0 ? getApp() : initializeApp({ apiKey, authDomain, projectId, appId });

    // Avoid IndexedDB persistence: Android Chrome Custom Tabs / WebViews frequently stall
    // IndexedDB open calls and fail with `Firebase: DB_TIMEOUT (auth/internal-error)`.
    let auth: Auth;
    try {
      auth = initializeAuth(app, {
        persistence: [browserLocalPersistence, browserSessionPersistence, inMemoryPersistence],
        popupRedirectResolver: browserPopupRedirectResolver,
      });
    } catch {
      auth = getAuth(app);
    }

    const emulatorHost = env.VITE_FIREBASE_AUTH_EMULATOR_HOST;
    if (emulatorHost && !emulatorConnected) {
      const emulatorUrl = emulatorHost.startsWith('http') ? emulatorHost : `http://${emulatorHost}`;
      connectAuthEmulator(auth, emulatorUrl, { disableWarnings: true });
      emulatorConnected = true;
    }

    return auth;
  })().catch((err: unknown) => {
    cachedAuthPromise = null;
    throw err;
  });

  return cachedAuthPromise;
}

class DefaultFirebaseAuthGateway implements FirebaseAuthGateway {
  async signInWithGoogle(): Promise<string> {
    const [auth, { GoogleAuthProvider, signInWithPopup }] = await Promise.all([
      getFirebaseAuthInstance(),
      import('firebase/auth'),
    ]);
    const provider = new GoogleAuthProvider();
    provider.setCustomParameters({ prompt: 'select_account' });
    const credential = await signInWithPopup(auth, provider);
    return credential.user.getIdToken();
  }

  async getFreshIdToken(forceRefresh = false): Promise<string | null> {
    if (!env.VITE_FIREBASE_API_KEY) {
      return null;
    }
    const auth = await getFirebaseAuthInstance();
    await auth.authStateReady();
    if (!auth.currentUser) {
      return null;
    }
    return auth.currentUser.getIdToken(forceRefresh);
  }

  async signOut(): Promise<void> {
    if (!env.VITE_FIREBASE_API_KEY) {
      return;
    }
    const [auth, { signOut }] = await Promise.all([
      getFirebaseAuthInstance(),
      import('firebase/auth'),
    ]);
    await signOut(auth);
  }
}

class BackendAuthApi implements AuthApi {
  constructor(
    private readonly client: ApiClient,
    private readonly firebaseGateway: FirebaseAuthGateway,
  ) {}

  async getAuthConfig(): Promise<AuthConfig> {
    const data: unknown = await this.client.get('/api/v1/auth/config', { skipAuth: true });
    return AuthConfigSchema.parse(data);
  }

  async devLogin(): Promise<DevLoginResponse> {
    const data: unknown = await this.client.post('/api/v1/auth/dev-login', {}, { skipAuth: true });
    return DevLoginResponseSchema.parse(data);
  }

  async signInWithGoogle(): Promise<string> {
    return this.firebaseGateway.signInWithGoogle();
  }

  async getFreshIdToken(forceRefresh = false): Promise<string | null> {
    if (!this.firebaseGateway.getFreshIdToken) {
      return null;
    }
    return this.firebaseGateway.getFreshIdToken(forceRefresh);
  }

  async signOutExternal(): Promise<void> {
    await this.firebaseGateway.signOut();
  }

  async getMe(): Promise<AuthMeResponse> {
    const data: unknown = await this.client.get('/api/v1/auth/me');
    return AuthMeResponseSchema.parse(data);
  }

  async updateProfile(payload: UpdateProfileRequest): Promise<AuthMeResponse> {
    const validated = UpdateProfileRequestSchema.parse(payload);
    const data: unknown = await this.client.patch('/api/v1/auth/profile', validated);
    return AuthMeResponseSchema.parse(data);
  }

  async getSettings(): Promise<UserSettings> {
    const data: unknown = await this.client.get('/api/v1/auth/settings');
    return UserSettingsSchema.parse(data);
  }

  async updateSettings(payload: UpdateSettingsRequest): Promise<UserSettings> {
    const validated = UpdateSettingsRequestSchema.parse(payload);
    const data: unknown = await this.client.patch('/api/v1/auth/settings', validated);
    return UserSettingsSchema.parse(data);
  }

  async getToggles(): Promise<UserToggles> {
    const data: unknown = await this.client.get('/api/v1/auth/toggles');
    return UserTogglesSchema.parse(data);
  }

  async updateToggles(payload: UpdateTogglesRequest): Promise<UserToggles> {
    const validated = UpdateTogglesRequestSchema.parse(payload);
    const data: unknown = await this.client.put('/api/v1/auth/toggles', validated);
    return UserTogglesSchema.parse(data);
  }

  async listApiKeys(): Promise<ApiKeysResponse> {
    const data: unknown = await this.client.get('/api/v1/auth/api-keys');
    return ApiKeysResponseSchema.parse(data);
  }

  async upsertApiKey(provider: ProviderId, payload: UpsertApiKeyRequest): Promise<ApiKeyStatus> {
    const validated = UpsertApiKeyRequestSchema.parse(payload);
    const data: unknown = await this.client.put(`/api/v1/auth/api-keys/${provider}`, validated);
    return ApiKeyStatusSchema.parse(data);
  }

  async deleteApiKey(provider: ProviderId): Promise<void> {
    await this.client.delete(`/api/v1/auth/api-keys/${provider}`);
  }

  async verifyApiKey(provider: ProviderId): Promise<VerifyApiKeyResponse> {
    const data: unknown = await this.client.post(`/api/v1/auth/api-keys/${provider}/verify`, {});
    return VerifyApiKeyResponseSchema.parse(data);
  }
}

/**
 * Creates the production `AuthApi` adapter backed by `ApiClient`, Zod response parsing,
 * and modular Firebase Web Auth loaded lazily on demand.
 */
export function createBackendAuthApi(
  client: ApiClient,
  firebaseGateway: FirebaseAuthGateway = new DefaultFirebaseAuthGateway(),
): AuthApi {
  return new BackendAuthApi(client, firebaseGateway);
}
