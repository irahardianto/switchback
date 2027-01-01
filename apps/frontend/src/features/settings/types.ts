import { z } from 'zod';
import { PROVIDER_SLOT_ORDER } from '@/features/auth';
import type {
  ApiKeyStatus,
  AuthMeResponse,
  CoachPersona,
  GarminRegion,
  LlmProviderPreference,
  MetricToggles,
  ProviderId,
  RecoverySensitivity,
  SportId,
  SportToggles,
  ThemePreference,
  Units,
  UpdateProfileRequest,
  UpdateSettingsRequest,
  UpdateTogglesRequest,
  UpsertApiKeyRequest,
  UserSettings,
  UserToggles,
  VerifyApiKeyResponse,
} from '@/features/auth';

export { PROVIDER_SLOT_ORDER };
export type {
  ApiKeyStatus,
  AuthMeResponse,
  CoachPersona,
  GarminRegion,
  LlmProviderPreference,
  MetricToggles,
  ProviderId,
  RecoverySensitivity,
  SportId,
  SportToggles,
  ThemePreference,
  Units,
  UpdateProfileRequest,
  UpdateSettingsRequest,
  UpdateTogglesRequest,
  UpsertApiKeyRequest,
  UserSettings,
  UserToggles,
  VerifyApiKeyResponse,
};

/** Metadata describing one of the four BYOK integration slots. */
export interface ProviderSlotMeta {
  readonly provider: ProviderId;
  readonly title: string;
  readonly description: string;
  readonly placeholder: string;
  readonly supportsRegion: boolean;
  readonly fallbackNote: string;
}

/** Static metadata for all 4 Switchback BYOK slots in deterministic display order. */
export const PROVIDER_SLOT_META: Readonly<Record<ProviderId, ProviderSlotMeta>> = {
  garmin_personal_api: {
    provider: 'garmin_personal_api',
    title: 'Garmin Connect Personal API',
    description: 'Syncs daily wellness (sleep, HRV, RHR, Body Battery) and multi-sport FIT files.',
    placeholder: 'Paste Garmin Personal API token…',
    supportsRegion: true,
    fallbackNote: 'Required for automated morning and evening Garmin telemetry sync.',
  },
  typesafe_jev: {
    provider: 'typesafe_jev',
    title: 'TypeSafe Jev (System One)',
    description: 'Deterministic-first training load & overtraining risk triage classifier.',
    placeholder: 'Paste TypeSafe Jev API key…',
    supportsRegion: false,
    fallbackNote: 'Falls back to server default or deterministic engine rules when unconfigured.',
  },
  gemini: {
    provider: 'gemini',
    title: 'Google Gemini Developer API',
    description: 'Primary conversational AI Coach synthesis and training plan adaptation.',
    placeholder: 'Paste Gemini API key…',
    supportsRegion: false,
    fallbackNote: 'Optional personal key; uses server default if available.',
  },
  openrouter: {
    provider: 'openrouter',
    title: 'OpenRouter LLM Fallback',
    description: 'Secondary multi-model LLM routing when primary Gemini synthesis is unavailable.',
    placeholder: 'Paste OpenRouter API key…',
    supportsRegion: false,
    fallbackNote: 'Optional fallback key for AI Coach conversations.',
  },
};

/** Sport visibility toggle descriptor. */
export interface CuratedToggleItem<K extends string> {
  readonly key: K;
  readonly label: string;
  readonly description: string;
}

/** Curated sport visibility toggles matching `SportToggles`. */
export const CURATED_SPORT_ITEMS: readonly CuratedToggleItem<keyof SportToggles>[] = [
  {
    key: 'running',
    label: 'Running',
    description: 'Road, trail, and track runs with VDOT pacing.',
  },
  {
    key: 'cycling',
    label: 'Cycling',
    description: 'Road, gravel, and indoor rides with FTP power.',
  },
  {
    key: 'swimming',
    label: 'Swimming',
    description: 'Pool and open-water sessions with CSS pace.',
  },
  { key: 'triathlon', label: 'Triathlon', description: 'Multi-sport brick and race sessions.' },
  { key: 'strength', label: 'Strength', description: 'Resistance volume and durability tracking.' },
  { key: 'other', label: 'Other', description: 'Hiking, alpine touring, and cross-training.' },
];

/** Curated physiological metric visibility toggles matching `MetricToggles`. */
export const CURATED_METRIC_ITEMS: readonly CuratedToggleItem<keyof MetricToggles>[] = [
  {
    key: 'sleep',
    label: 'Sleep & Debt',
    description: 'Overnight duration, stages, and 7-day debt.',
  },
  {
    key: 'hrv',
    label: 'HRV (Overnight)',
    description: 'Nightly HRV vs 7-day and 30-day baselines.',
  },
  { key: 'resting_hr', label: 'Resting HR', description: 'Morning resting heart rate trend.' },
  {
    key: 'body_battery',
    label: 'Body Battery',
    description: 'Morning recharge and daily drain balance.',
  },
  { key: 'stress', label: 'Daily Stress', description: 'All-day autonomic stress score.' },
  { key: 'spo2', label: 'SpO2', description: 'Blood oxygen saturation for altitude tracking.' },
  {
    key: 'vo2_max',
    label: 'VO2 Max',
    description: 'Garmin running and cycling VO2 Max estimates.',
  },
  { key: 'hr_zones', label: 'HR Zones', description: 'Z1–Z5 time-in-zone distribution bars.' },
  { key: 'weight', label: 'Body Weight', description: 'Weight trend and W/kg power ratio.' },
  {
    key: 'strength_load',
    label: 'Strength Load',
    description: 'Resistance training load & tonnage.',
  },
  { key: 'steps', label: 'Daily Steps', description: 'Non-exercise daily step volume.' },
  { key: 'hydration', label: 'Hydration', description: 'Daily fluid intake tracking.' },
];

const CURATED_TIMEZONES: readonly string[] = [
  'UTC',
  'America/Denver',
  'America/Los_Angeles',
  'America/Chicago',
  'America/New_York',
  'America/Vancouver',
  'Europe/London',
  'Europe/Zurich',
  'Europe/Paris',
  'Europe/Berlin',
  'Asia/Tokyo',
  'Asia/Singapore',
  'Asia/Jakarta',
  'Asia/Shanghai',
  'Australia/Sydney',
  'Pacific/Auckland',
];

/** Option shape compatible with `BaseSelect`. */
export interface SettingsSelectOption {
  readonly value: string;
  readonly label: string;
  readonly disabled?: boolean | undefined;
}

/** Builds IANA timezone `<select>` options, always preserving the user's active timezone. */
export function buildTimezoneOptions(activeTimezone?: string | null): SettingsSelectOption[] {
  const set = new Set<string>(CURATED_TIMEZONES);
  if (activeTimezone && activeTimezone.trim().length > 0) {
    set.add(activeTimezone.trim());
  }
  return Array.from(set)
    .toSorted((a, b) => a.localeCompare(b))
    .map((tz) => ({ value: tz, label: tz.replace(/_/g, ' ') }));
}

const HHMM_REGEX = /^([01][0-9]|2[0-3]):[0-5][0-9]$/;

/** Returns `true` when `value` matches strict 24-hour `HH:MM` format. */
export function isValidTimeHHMM(value: string): boolean {
  return HHMM_REGEX.test(value);
}

function hasControlCharacters(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code < 0x20 || code === 0x7f) {
      return true;
    }
  }
  return false;
}

const ApiKeySchema = z
  .string()
  .trim()
  .min(12, 'API key must be at least 12 characters.')
  .max(4096, 'API key must be at most 4096 characters.')
  .refine((val) => !hasControlCharacters(val), 'API key must not contain control characters.');

/**
 * Validates a write-only BYOK secret before submission.
 *
 * @param rawKey - User-entered plaintext API key.
 * @returns Validation message string or `null` if valid.
 */
export function validateApiKeyValue(rawKey: string): string | null {
  const parsed = ApiKeySchema.safeParse(rawKey);
  if (parsed.success) {
    return null;
  }
  return parsed.error.issues[0]?.message ?? 'Invalid API key.';
}

/**
 * Formats a masked BYOK preview string (`••••9f2A`) without exposing plaintext.
 *
 * @param maskedSuffix - Last 4 characters stored by backend, or `null`.
 */
export function formatMaskedKeyPreview(maskedSuffix: string | null): string {
  if (!maskedSuffix) {
    return '•••• ••••';
  }
  return `••••${maskedSuffix}`;
}
