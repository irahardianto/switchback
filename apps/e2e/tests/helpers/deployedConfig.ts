import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HELPERS_DIR = path.dirname(fileURLToPath(import.meta.url));
const E2E_ROOT_DIR = path.resolve(HELPERS_DIR, '..', '..');
const DEFAULT_ENV_FILE = path.join(E2E_ROOT_DIR, '.env.e2e');

/** Validated configuration for running Playwright E2E tests against a deployed environment. */
export interface DeployedE2eConfig {
  readonly baseUrl: string;
  readonly firebaseProjectId: string;
  readonly firebaseApiKey: string;
  readonly firebaseUid: string;
  readonly firebaseEmail: string;
  readonly firebaseAdminSa: string;
  readonly gcpAccessToken: string | undefined;
  readonly preMintedIdToken: string | undefined;
}

function parseDotEnvFile(filePath: string): ReadonlyMap<string, string> {
  const values = new Map<string, string>();
  if (!fs.existsSync(filePath)) {
    return values;
  }

  const content = fs.readFileSync(filePath, 'utf8');
  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#')) {
      continue;
    }
    const eqIndex = line.indexOf('=');
    if (eqIndex <= 0) {
      continue;
    }
    const key = line.slice(0, eqIndex).trim();
    let value = line.slice(eqIndex + 1).trim();
    if (
      (value.startsWith('"') && value.endsWith('"')) ||
      (value.startsWith("'") && value.endsWith("'"))
    ) {
      value = value.slice(1, -1);
    }
    if (key) {
      values.set(key, value);
    }
  }
  return values;
}

let cachedFileVars: ReadonlyMap<string, string> | null = null;

function readEnvValue(name: string): string | undefined {
  const fromProcess = process.env[name]?.trim();
  if (fromProcess) {
    return fromProcess;
  }
  if (!cachedFileVars) {
    const envFilePath = process.env['E2E_ENV_FILE']?.trim() || DEFAULT_ENV_FILE;
    cachedFileVars = parseDotEnvFile(envFilePath);
  }
  const fromFile = cachedFileVars.get(name)?.trim();
  return fromFile || undefined;
}

function requireHttpsUrl(raw: string | undefined, name: string): string {
  if (!raw) {
    throw new Error(
      `Missing required deployed E2E variable ${name}. Configure apps/e2e/.env.e2e or pass ${name} in the environment.`,
    );
  }
  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    throw new Error(`Invalid URL in ${name}: "${raw}"`);
  }
  if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
    throw new Error(`Unsupported protocol in ${name}: "${parsed.protocol}"`);
  }
  return raw.replace(/\/+$/, '');
}

function requireNonEmpty(raw: string | undefined, name: string): string {
  if (!raw) {
    throw new Error(
      `Missing required deployed E2E variable ${name}. Configure apps/e2e/.env.e2e or pass ${name} in the environment.`,
    );
  }
  return raw;
}

/**
 * Resolves the optional deployed base URL without failing when running local sandbox tests.
 */
export function resolveOptionalDeployedBaseUrl(): string | undefined {
  const raw = readEnvValue('E2E_BASE_URL') ?? readEnvValue('BASE_URL');
  return raw ? raw.replace(/\/+$/, '') : undefined;
}

/**
 * Loads and strictly validates all configuration required for deployed-environment E2E runs.
 *
 * Precedence: process environment variables override `apps/e2e/.env.e2e` (git-ignored).
 */
export function loadDeployedE2eConfig(): DeployedE2eConfig {
  const baseUrl = requireHttpsUrl(
    readEnvValue('E2E_BASE_URL') ?? readEnvValue('BASE_URL'),
    'E2E_BASE_URL',
  );
  const firebaseProjectId = requireNonEmpty(
    readEnvValue('E2E_FIREBASE_PROJECT_ID'),
    'E2E_FIREBASE_PROJECT_ID',
  );
  const firebaseApiKey = requireNonEmpty(
    readEnvValue('E2E_FIREBASE_API_KEY'),
    'E2E_FIREBASE_API_KEY',
  );
  const firebaseUid = requireNonEmpty(readEnvValue('E2E_FIREBASE_UID'), 'E2E_FIREBASE_UID');
  const firebaseEmail = requireNonEmpty(
    readEnvValue('E2E_FIREBASE_EMAIL'),
    'E2E_FIREBASE_EMAIL',
  ).toLowerCase();

  const firebaseAdminSa =
    readEnvValue('E2E_FIREBASE_ADMIN_SA') ??
    `firebase-adminsdk-fbsvc@${firebaseProjectId}.iam.gserviceaccount.com`;

  return {
    baseUrl,
    firebaseProjectId,
    firebaseApiKey,
    firebaseUid,
    firebaseEmail,
    firebaseAdminSa,
    gcpAccessToken: readEnvValue('E2E_GCP_ACCESS_TOKEN'),
    preMintedIdToken: readEnvValue('E2E_FIREBASE_ID_TOKEN'),
  };
}
