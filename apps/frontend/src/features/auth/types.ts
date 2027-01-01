import { z } from 'zod';

/** Supported authentication modes returned by `GET /api/v1/auth/config`. */
export const AuthModeSchema = z.enum(['dev_bypass', 'firebase']);
export type AuthMode = z.infer<typeof AuthModeSchema>;

/** Supported sport identifiers matching `api_contracts.md`. */
export const SportIdSchema = z.enum([
  'running',
  'cycling',
  'swimming',
  'triathlon',
  'strength',
  'other',
]);
export type SportId = z.infer<typeof SportIdSchema>;

/** Preferred measurement unit system. */
export const UnitsSchema = z.enum(['metric', 'imperial']);
export type Units = z.infer<typeof UnitsSchema>;

/** Optional athlete sex field for physiology defaults. */
export const SexSchema = z.enum(['female', 'male', 'non_binary', 'prefer_not_to_say']);
export type Sex = z.infer<typeof SexSchema>;

/** Supported Garmin Personal API regions. */
export const GarminRegionSchema = z.enum(['global', 'china']);
export type GarminRegion = z.infer<typeof GarminRegionSchema>;

/** Supported LLM provider selection preferences. */
export const LlmProviderPreferenceSchema = z.enum(['auto', 'gemini', 'openrouter']);
export type LlmProviderPreference = z.infer<typeof LlmProviderPreferenceSchema>;

/** Supported UI theme preference values. */
export const ThemePreferenceSchema = z.enum(['light', 'dark', 'system']);
export type ThemePreference = z.infer<typeof ThemePreferenceSchema>;

/** Supported AI Coach communication personas. */
export const CoachPersonaSchema = z.enum(['pragmatic_alpine', 'data_driven', 'encouraging']);
export type CoachPersona = z.infer<typeof CoachPersonaSchema>;

/** Supported recovery sensitivity presets. */
export const RecoverySensitivitySchema = z.enum(['conservative', 'balanced', 'aggressive']);
export type RecoverySensitivity = z.infer<typeof RecoverySensitivitySchema>;

/** Supported BYOK external provider slot IDs. */
export const ProviderIdSchema = z.enum([
  'garmin_personal_api',
  'typesafe_jev',
  'gemini',
  'openrouter',
]);
export type ProviderId = z.infer<typeof ProviderIdSchema>;

/** Canonical ordered list of BYOK provider slots returned by `GET /api/v1/auth/api-keys`. */
export const PROVIDER_SLOT_ORDER: readonly ProviderId[] = [
  'garmin_personal_api',
  'typesafe_jev',
  'gemini',
  'openrouter',
];

/** Public auth bootstrap configuration (`GET /api/v1/auth/config`). */
export const AuthConfigSchema = z.object({
  auth_mode: AuthModeSchema,
  dev_login_enabled: z.boolean(),
  firebase_project_id: z.string().nullable(),
});
export type AuthConfig = z.infer<typeof AuthConfigSchema>;

/** Authenticated athlete profile (`GET /api/v1/auth/me`). */
export const AuthMeResponseSchema = z.object({
  uid: z.string().min(1),
  email: z.string().min(1),
  display_name: z.string().min(1),
  photo_url: z.string().nullable(),
  timezone: z.string().min(1),
  units: UnitsSchema,
  date_of_birth: z.string().nullable(),
  height_cm: z.number().nullable(),
  sex: SexSchema.nullable(),
  primary_sports: z.array(SportIdSchema),
  auth_mode: AuthModeSchema,
  created_at: z.string().min(1),
  updated_at: z.string().min(1),
});
export type AuthMeResponse = z.infer<typeof AuthMeResponseSchema>;

/** Local dev login response (`POST /api/v1/auth/dev-login`). */
export const DevLoginResponseSchema = z.object({
  access_token: z.string().min(1),
  token_type: z.literal('Bearer'),
  expires_in: z.number().int().positive(),
  user: AuthMeResponseSchema,
});
export type DevLoginResponse = z.infer<typeof DevLoginResponseSchema>;

/** Partial profile update request (`PATCH /api/v1/auth/profile`). */
export const UpdateProfileRequestSchema = z.object({
  display_name: z.string().trim().min(1).max(80).optional(),
  timezone: z.string().min(1).optional(),
  units: UnitsSchema.optional(),
  date_of_birth: z.string().nullable().optional(),
  height_cm: z.number().min(100).max(250).nullable().optional(),
  sex: SexSchema.nullable().optional(),
  primary_sports: z.array(SportIdSchema).optional(),
});
export type UpdateProfileRequest = z.infer<typeof UpdateProfileRequestSchema>;

const TimeHHMMSchema = z.string().regex(/^([01][0-9]|2[0-3]):[0-5][0-9]$/, 'Expected HH:MM');

/** Athlete application settings (`GET /api/v1/auth/settings`). */
export const UserSettingsSchema = z.object({
  morning_sync_time: TimeHHMMSchema,
  evening_sync_time: TimeHHMMSchema,
  auto_sync_enabled: z.boolean(),
  garmin_region: GarminRegionSchema,
  llm_provider_preference: LlmProviderPreferenceSchema,
  llm_model: z.string().nullable(),
  theme_preference: ThemePreferenceSchema,
  coach_persona: CoachPersonaSchema,
  recovery_sensitivity: RecoverySensitivitySchema,
  updated_at: z.string().min(1),
});
export type UserSettings = z.infer<typeof UserSettingsSchema>;

/** Partial settings update payload (`PATCH /api/v1/auth/settings`). */
export const UpdateSettingsRequestSchema = UserSettingsSchema.omit({ updated_at: true }).partial();
export type UpdateSettingsRequest = z.infer<typeof UpdateSettingsRequestSchema>;

/** Sport visibility toggle map. */
export const SportTogglesSchema = z.object({
  running: z.boolean(),
  cycling: z.boolean(),
  swimming: z.boolean(),
  triathlon: z.boolean(),
  strength: z.boolean(),
  other: z.boolean(),
});
export type SportToggles = z.infer<typeof SportTogglesSchema>;

/** Metric visibility toggle map. */
export const MetricTogglesSchema = z.object({
  sleep: z.boolean(),
  hrv: z.boolean(),
  resting_hr: z.boolean(),
  body_battery: z.boolean(),
  stress: z.boolean(),
  spo2: z.boolean(),
  vo2_max: z.boolean(),
  hr_zones: z.boolean(),
  weight: z.boolean(),
  strength_load: z.boolean(),
  steps: z.boolean(),
  hydration: z.boolean(),
});
export type MetricToggles = z.infer<typeof MetricTogglesSchema>;

/** Full sport/metric toggle response (`GET /api/v1/auth/toggles`). */
export const UserTogglesSchema = z.object({
  sports: SportTogglesSchema,
  metrics: MetricTogglesSchema,
  updated_at: z.string().min(1),
});
export type UserToggles = z.infer<typeof UserTogglesSchema>;

/** Full toggle replacement payload (`PUT /api/v1/auth/toggles`). */
export const UpdateTogglesRequestSchema = z.object({
  sports: SportTogglesSchema,
  metrics: MetricTogglesSchema,
});
export type UpdateTogglesRequest = z.infer<typeof UpdateTogglesRequestSchema>;

/** Masked BYOK API key metadata (never contains plaintext secrets). */
export const ApiKeyStatusSchema = z.object({
  provider: ProviderIdSchema,
  configured: z.boolean(),
  masked_suffix: z.string().nullable(),
  label: z.string().nullable(),
  region: GarminRegionSchema.nullable(),
  updated_at: z.string().nullable(),
});
export type ApiKeyStatus = z.infer<typeof ApiKeyStatusSchema>;

/** Read-only BYOK slot listing (`GET /api/v1/auth/api-keys`). */
export const ApiKeysResponseSchema = z.object({
  keys: z.array(ApiKeyStatusSchema),
});
export type ApiKeysResponse = z.infer<typeof ApiKeysResponseSchema>;

function hasControlCharacters(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code < 0x20 || code === 0x7f) {
      return true;
    }
  }
  return false;
}

/** Write-only BYOK upsert/rotation payload (`PUT /api/v1/auth/api-keys/{provider}`). */
export const UpsertApiKeyRequestSchema = z.object({
  api_key: z
    .string()
    .trim()
    .min(12, 'API key must be at least 12 characters.')
    .max(4096, 'API key must be at most 4096 characters.')
    .refine(
      (value) => !hasControlCharacters(value),
      'API key must not contain control characters.',
    ),
  label: z.string().trim().min(1).max(60).nullable().optional(),
  region: GarminRegionSchema.nullable().optional(),
});
export type UpsertApiKeyRequest = z.infer<typeof UpsertApiKeyRequestSchema>;

/** Provider API key verification response (`POST /api/v1/auth/api-keys/{provider}/verify`). */
export const VerifyApiKeyResponseSchema = z.object({
  provider: ProviderIdSchema,
  valid: z.boolean(),
  checked_at: z.string().min(1),
  mode: z.string().min(1),
  message: z.string(),
});
export type VerifyApiKeyResponse = z.infer<typeof VerifyApiKeyResponseSchema>;
