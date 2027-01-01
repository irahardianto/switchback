import { ApiProblemError } from '@/lib/apiClient';
import {
  PROVIDER_SLOT_ORDER,
  UpdateProfileRequestSchema,
  UpdateSettingsRequestSchema,
  UpdateTogglesRequestSchema,
  UpsertApiKeyRequestSchema,
} from '../types';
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
import type { AuthApi } from './index';

const MOCK_NOW = '2026-12-31T08:00:00Z';

function createInitialUser(): AuthMeResponse {
  return {
    uid: 'dev-athlete-001',
    email: 'athlete@switchback.local',
    display_name: 'Alex Mercer',
    photo_url: null,
    timezone: 'America/Denver',
    units: 'metric',
    date_of_birth: '1991-06-14',
    height_cm: 178,
    sex: 'male',
    primary_sports: ['running', 'cycling', 'swimming'],
    auth_mode: 'dev_bypass',
    created_at: '2026-11-01T00:00:00Z',
    updated_at: MOCK_NOW,
  };
}

function createInitialSettings(): UserSettings {
  return {
    morning_sync_time: '04:00',
    evening_sync_time: '20:00',
    auto_sync_enabled: true,
    garmin_region: 'global',
    llm_provider_preference: 'auto',
    llm_model: null,
    theme_preference: 'light',
    coach_persona: 'pragmatic_alpine',
    recovery_sensitivity: 'balanced',
    updated_at: MOCK_NOW,
  };
}

function createInitialToggles(): UserToggles {
  return {
    sports: {
      running: true,
      cycling: true,
      swimming: true,
      triathlon: true,
      strength: true,
      other: true,
    },
    metrics: {
      sleep: true,
      hrv: true,
      resting_hr: true,
      body_battery: true,
      stress: true,
      spo2: true,
      vo2_max: true,
      hr_zones: true,
      weight: true,
      strength_load: true,
      steps: false,
      hydration: false,
    },
    updated_at: MOCK_NOW,
  };
}

function createInitialApiKeys(): Map<ProviderId, ApiKeyStatus> {
  const slots = new Map<ProviderId, ApiKeyStatus>();
  slots.set('garmin_personal_api', {
    provider: 'garmin_personal_api',
    configured: true,
    masked_suffix: '9f2A',
    label: 'Fenix 8 Personal Token',
    region: 'global',
    updated_at: '2026-12-15T10:22:00Z',
  });
  for (const provider of PROVIDER_SLOT_ORDER) {
    if (!slots.has(provider)) {
      slots.set(provider, {
        provider,
        configured: false,
        masked_suffix: null,
        label: null,
        region: null,
        updated_at: null,
      });
    }
  }
  return slots;
}

/**
 * Creates a deterministic seeded `AuthApi` double for `VITE_API_MODE=mock` and unit tests.
 * Never retains or echoes plaintext API keys; only stores the last 4 masked characters.
 */
export function createMockAuthApi(): AuthApi {
  let user = createInitialUser();
  let settings = createInitialSettings();
  let toggles = createInitialToggles();
  const apiKeySlots = createInitialApiKeys();

  const authConfig: AuthConfig = {
    auth_mode: 'dev_bypass',
    dev_login_enabled: true,
    firebase_project_id: null,
  };

  return {
    getAuthConfig(): Promise<AuthConfig> {
      return Promise.resolve({ ...authConfig });
    },

    devLogin(): Promise<DevLoginResponse> {
      return Promise.resolve({
        access_token: 'dev-local-token',
        token_type: 'Bearer',
        expires_in: 86_400,
        user: { ...user, primary_sports: [...user.primary_sports] },
      });
    },

    signInWithGoogle(): Promise<string> {
      return Promise.resolve('mock-firebase-token');
    },

    signOutExternal(): Promise<void> {
      return Promise.resolve();
    },

    getMe(): Promise<AuthMeResponse> {
      return Promise.resolve({ ...user, primary_sports: [...user.primary_sports] });
    },

    updateProfile(payload: UpdateProfileRequest): Promise<AuthMeResponse> {
      const validated = UpdateProfileRequestSchema.parse(payload);
      user = {
        ...user,
        ...(validated.display_name !== undefined ? { display_name: validated.display_name } : {}),
        ...(validated.timezone !== undefined ? { timezone: validated.timezone } : {}),
        ...(validated.units !== undefined ? { units: validated.units } : {}),
        ...(validated.date_of_birth !== undefined
          ? { date_of_birth: validated.date_of_birth }
          : {}),
        ...(validated.height_cm !== undefined ? { height_cm: validated.height_cm } : {}),
        ...(validated.sex !== undefined ? { sex: validated.sex } : {}),
        ...(validated.primary_sports !== undefined
          ? { primary_sports: [...validated.primary_sports] }
          : {}),
        updated_at: new Date().toISOString(),
      };
      return Promise.resolve({ ...user, primary_sports: [...user.primary_sports] });
    },

    getSettings(): Promise<UserSettings> {
      return Promise.resolve({ ...settings });
    },

    updateSettings(payload: UpdateSettingsRequest): Promise<UserSettings> {
      const validated = UpdateSettingsRequestSchema.parse(payload);
      settings = {
        ...settings,
        ...(validated.morning_sync_time !== undefined
          ? { morning_sync_time: validated.morning_sync_time }
          : {}),
        ...(validated.evening_sync_time !== undefined
          ? { evening_sync_time: validated.evening_sync_time }
          : {}),
        ...(validated.auto_sync_enabled !== undefined
          ? { auto_sync_enabled: validated.auto_sync_enabled }
          : {}),
        ...(validated.garmin_region !== undefined
          ? { garmin_region: validated.garmin_region }
          : {}),
        ...(validated.llm_provider_preference !== undefined
          ? { llm_provider_preference: validated.llm_provider_preference }
          : {}),
        ...(validated.llm_model !== undefined ? { llm_model: validated.llm_model } : {}),
        ...(validated.theme_preference !== undefined
          ? { theme_preference: validated.theme_preference }
          : {}),
        ...(validated.coach_persona !== undefined
          ? { coach_persona: validated.coach_persona }
          : {}),
        ...(validated.recovery_sensitivity !== undefined
          ? { recovery_sensitivity: validated.recovery_sensitivity }
          : {}),
        updated_at: new Date().toISOString(),
      };
      return Promise.resolve({ ...settings });
    },

    getToggles(): Promise<UserToggles> {
      return Promise.resolve({
        sports: { ...toggles.sports },
        metrics: { ...toggles.metrics },
        updated_at: toggles.updated_at,
      });
    },

    updateToggles(payload: UpdateTogglesRequest): Promise<UserToggles> {
      const validated = UpdateTogglesRequestSchema.parse(payload);
      toggles = {
        sports: { ...validated.sports },
        metrics: { ...validated.metrics },
        updated_at: new Date().toISOString(),
      };
      return Promise.resolve({
        sports: { ...toggles.sports },
        metrics: { ...toggles.metrics },
        updated_at: toggles.updated_at,
      });
    },

    listApiKeys(): Promise<ApiKeysResponse> {
      const keys = PROVIDER_SLOT_ORDER.map((provider) => {
        const entry = apiKeySlots.get(provider);
        if (entry) {
          return { ...entry };
        }
        return {
          provider,
          configured: false,
          masked_suffix: null,
          label: null,
          region: null,
          updated_at: null,
        };
      });
      return Promise.resolve({ keys });
    },

    upsertApiKey(provider: ProviderId, payload: UpsertApiKeyRequest): Promise<ApiKeyStatus> {
      const validated = UpsertApiKeyRequestSchema.parse(payload);
      // Retain only the last 4 characters — never store or echo plaintext secrets.
      const maskedSuffix = validated.api_key.slice(-4);
      const next: ApiKeyStatus = {
        provider,
        configured: true,
        masked_suffix: maskedSuffix,
        label: validated.label ?? null,
        region: provider === 'garmin_personal_api' ? (validated.region ?? 'global') : null,
        updated_at: new Date().toISOString(),
      };
      apiKeySlots.set(provider, next);
      return Promise.resolve({ ...next });
    },

    deleteApiKey(provider: ProviderId): Promise<void> {
      apiKeySlots.set(provider, {
        provider,
        configured: false,
        masked_suffix: null,
        label: null,
        region: null,
        updated_at: null,
      });
      return Promise.resolve();
    },

    verifyApiKey(provider: ProviderId): Promise<VerifyApiKeyResponse> {
      const entry = apiKeySlots.get(provider);
      if (!entry?.configured) {
        return Promise.reject(
          new ApiProblemError({
            status: 404,
            problemType: 'urn:switchback:problem:not-found',
            title: 'Not Found',
            detail: `No API key configured for ${provider}.`,
            instance: `/api/v1/auth/api-keys/${provider}/verify`,
            correlationId: 'mock-verify-not-found',
          }),
        );
      }
      return Promise.resolve({
        provider,
        valid: true,
        checked_at: new Date().toISOString(),
        mode: 'mock',
        message: 'Connection verified (mock mode).',
      });
    },
  };
}
