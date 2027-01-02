import { z } from 'zod';

const ApiModeSchema = z.enum(['backend', 'mock']);

const RawEnvSchema = z.object({
  VITE_API_MODE: ApiModeSchema.optional().default('backend'),
  VITE_API_BASE_URL: z.string().optional().default(''),
  VITE_STREAM_API_BASE_URL: z.string().optional().default(''),
  VITE_FIREBASE_API_KEY: z.string().optional(),
  VITE_FIREBASE_AUTH_DOMAIN: z.string().optional(),
  VITE_FIREBASE_PROJECT_ID: z.string().optional(),
  VITE_FIREBASE_APP_ID: z.string().optional(),
  VITE_FIREBASE_AUTH_EMULATOR_HOST: z.string().optional(),
});

/** Validated frontend runtime environment configuration. */
export type AppEnv = Readonly<{
  VITE_API_MODE: 'backend' | 'mock';
  VITE_API_BASE_URL: string;
  VITE_STREAM_API_BASE_URL: string;
  VITE_FIREBASE_API_KEY?: string | undefined;
  VITE_FIREBASE_AUTH_DOMAIN?: string | undefined;
  VITE_FIREBASE_PROJECT_ID?: string | undefined;
  VITE_FIREBASE_APP_ID?: string | undefined;
  VITE_FIREBASE_AUTH_EMULATOR_HOST?: string | undefined;
}>;

/**
 * Parses and validates raw Vite environment variables.
 *
 * @param raw - Environment map (defaults to `import.meta.env`).
 * @returns Validated immutable configuration object.
 */
export function parseEnv(raw: Record<string, unknown>): AppEnv {
  const normalized: Record<string, unknown> = {
    ...raw,
    VITE_API_MODE: raw['VITE_API_MODE'] === '' ? undefined : raw['VITE_API_MODE'],
    VITE_API_BASE_URL: raw['VITE_API_BASE_URL'] ?? '',
    VITE_STREAM_API_BASE_URL: raw['VITE_STREAM_API_BASE_URL'] ?? '',
  };
  const parsed = RawEnvSchema.parse(normalized);
  return {
    VITE_API_MODE: parsed.VITE_API_MODE,
    VITE_API_BASE_URL: parsed.VITE_API_BASE_URL.replace(/\/+$/, ''),
    VITE_STREAM_API_BASE_URL: parsed.VITE_STREAM_API_BASE_URL.replace(/\/+$/, ''),
    VITE_FIREBASE_API_KEY: parsed.VITE_FIREBASE_API_KEY || undefined,
    VITE_FIREBASE_AUTH_DOMAIN: parsed.VITE_FIREBASE_AUTH_DOMAIN || undefined,
    VITE_FIREBASE_PROJECT_ID: parsed.VITE_FIREBASE_PROJECT_ID || undefined,
    VITE_FIREBASE_APP_ID: parsed.VITE_FIREBASE_APP_ID || undefined,
    VITE_FIREBASE_AUTH_EMULATOR_HOST: parsed.VITE_FIREBASE_AUTH_EMULATOR_HOST || undefined,
  };
}

/** Single validated source of truth for frontend environment variables. */
export const env: AppEnv = parseEnv(import.meta.env);
