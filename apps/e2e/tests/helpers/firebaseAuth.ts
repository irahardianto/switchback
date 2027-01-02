import { execFileSync } from 'node:child_process';
import { expect, type Page } from '@playwright/test';
import { loadDeployedE2eConfig, type DeployedE2eConfig } from './deployedConfig';

const SESSION_TOKEN_KEY = 'switchback-access-token';
const FIREBASE_CUSTOM_TOKEN_AUD =
  'https://identitytoolkit.googleapis.com/google.identity.identitytoolkit.v1.IdentityToolkit';
const TOKEN_REFRESH_MARGIN_SECS = 300;
const HTTP_TIMEOUT_MS = 15_000;

/** Decoded subset of Firebase ID token claims verified before browser injection. */
export interface VerifiedFirebaseTokenClaims {
  readonly iss: string;
  readonly aud: string;
  readonly sub: string;
  readonly email: string;
  readonly email_verified: boolean;
  readonly exp: number;
  readonly iat: number;
}

/** Minted Firebase ID token paired with its validated JWT claims. */
export interface MintedFirebaseSession {
  readonly idToken: string;
  readonly claims: VerifiedFirebaseTokenClaims;
}

interface SignJwtResponse {
  readonly signedJwt?: string;
}

interface ExchangeCustomTokenResponse {
  readonly idToken?: string;
  readonly error?: { readonly message?: string };
}

let cachedSession: MintedFirebaseSession | null = null;

function decodeAndVerifyIdTokenClaims(
  idToken: string,
  expectedProjectId: string,
  expectedEmail: string,
): VerifiedFirebaseTokenClaims {
  const segments = idToken.split('.');
  const payloadB64 = segments[1];
  if (segments.length !== 3 || !payloadB64) {
    throw new Error('Firebase ID token is malformed (expected 3 JWT segments).');
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(Buffer.from(payloadB64, 'base64url').toString('utf8'));
  } catch {
    throw new Error('Unable to decode Firebase ID token payload JSON.');
  }

  if (typeof parsed !== 'object' || parsed === null) {
    throw new Error('Firebase ID token payload must be a JSON object.');
  }

  const record = parsed as Record<string, unknown>;
  const iss = typeof record['iss'] === 'string' ? record['iss'] : '';
  const aud = typeof record['aud'] === 'string' ? record['aud'] : '';
  const sub = typeof record['sub'] === 'string' ? record['sub'] : '';
  const email = typeof record['email'] === 'string' ? record['email'].trim().toLowerCase() : '';
  const emailVerified = record['email_verified'] === true;
  const exp = typeof record['exp'] === 'number' ? record['exp'] : 0;
  const iat = typeof record['iat'] === 'number' ? record['iat'] : 0;

  const expectedIss = `https://securetoken.google.com/${expectedProjectId}`;
  if (iss !== expectedIss || aud !== expectedProjectId) {
    throw new Error(
      `Firebase ID token issuer/audience mismatch (got iss=${iss}, aud=${aud}, expected project=${expectedProjectId}).`,
    );
  }
  if (!sub || !email) {
    throw new Error('Firebase ID token is missing required sub or email claim.');
  }
  if (!emailVerified) {
    throw new Error(
      `Firebase E2E user ${email} does not have email_verified=true. Update the account via ensure-firebase-test-user.mjs.`,
    );
  }
  if (email !== expectedEmail) {
    throw new Error(
      `Firebase ID token email (${email}) does not match configured E2E_FIREBASE_EMAIL (${expectedEmail}).`,
    );
  }
  const nowSecs = Math.floor(Date.now() / 1000);
  if (exp <= nowSecs) {
    throw new Error('Firebase ID token is already expired.');
  }

  return {
    iss,
    aud,
    sub,
    email,
    email_verified: true,
    exp,
    iat,
  };
}

function resolveGcpAccessToken(config: DeployedE2eConfig): string {
  if (config.gcpAccessToken) {
    return config.gcpAccessToken;
  }
  try {
    const token = execFileSync('gcloud', ['auth', 'print-access-token'], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'pipe'],
      timeout: HTTP_TIMEOUT_MS,
    }).trim();
    if (!token) {
      throw new Error('gcloud returned an empty access token.');
    }
    return token;
  } catch (err: unknown) {
    const detail = err instanceof Error ? err.message : String(err);
    throw new Error(
      `Failed to obtain GCP access token via 'gcloud auth print-access-token' (or set E2E_GCP_ACCESS_TOKEN): ${detail}`,
    );
  }
}

async function signFirebaseCustomToken(
  config: DeployedE2eConfig,
  gcpAccessToken: string,
): Promise<string> {
  const nowSecs = Math.floor(Date.now() / 1000);
  const customTokenPayload = JSON.stringify({
    iss: config.firebaseAdminSa,
    sub: config.firebaseAdminSa,
    aud: FIREBASE_CUSTOM_TOKEN_AUD,
    iat: nowSecs,
    exp: nowSecs + 3600,
    uid: config.firebaseUid,
  });

  const signUrl = `https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/${encodeURIComponent(config.firebaseAdminSa)}:signJwt`;
  const response = await fetch(signUrl, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${gcpAccessToken}`,
      'x-goog-user-project': config.firebaseProjectId,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify({ payload: customTokenPayload }),
    signal: AbortSignal.timeout(HTTP_TIMEOUT_MS),
  });

  if (!response.ok) {
    const errorText = await response.text();
    throw new Error(
      `IAM Credentials signJwt failed (HTTP ${response.status}) for ${config.firebaseAdminSa}. Ensure caller has roles/iam.serviceAccountTokenCreator on that service account. Response: ${errorText}`,
    );
  }

  const body = (await response.json()) as SignJwtResponse;
  if (!body.signedJwt) {
    throw new Error('IAM Credentials signJwt succeeded without returning signedJwt.');
  }
  return body.signedJwt;
}

async function exchangeCustomTokenForIdToken(
  config: DeployedE2eConfig,
  customToken: string,
): Promise<string> {
  const exchangeUrl = `https://identitytoolkit.googleapis.com/v1/accounts:signInWithCustomToken?key=${encodeURIComponent(config.firebaseApiKey)}`;
  const response = await fetch(exchangeUrl, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
    },
    body: JSON.stringify({
      token: customToken,
      returnSecureToken: true,
    }),
    signal: AbortSignal.timeout(HTTP_TIMEOUT_MS),
  });

  const body = (await response.json()) as ExchangeCustomTokenResponse;
  if (!response.ok || !body.idToken) {
    const message = body.error?.message ?? `HTTP ${response.status}`;
    throw new Error(`Firebase signInWithCustomToken failed: ${message}`);
  }
  return body.idToken;
}

/**
 * Mints (and caches for the test run) a genuine RS256 Firebase ID token for the reusable
 * deployed E2E test account using keyless GCP IAM custom-token signing.
 */
export async function getDeployedFirebaseSession(
  config: DeployedE2eConfig = loadDeployedE2eConfig(),
): Promise<MintedFirebaseSession> {
  const nowSecs = Math.floor(Date.now() / 1000);
  if (cachedSession && cachedSession.claims.exp - nowSecs > TOKEN_REFRESH_MARGIN_SECS) {
    return cachedSession;
  }

  const idToken = config.preMintedIdToken
    ? config.preMintedIdToken
    : await exchangeCustomTokenForIdToken(
        config,
        await signFirebaseCustomToken(config, resolveGcpAccessToken(config)),
      );

  const claims = decodeAndVerifyIdTokenClaims(
    idToken,
    config.firebaseProjectId,
    config.firebaseEmail,
  );

  cachedSession = { idToken, claims };
  return cachedSession;
}

/**
 * Authenticates the Playwright browser session against the deployed Switchback app using
 * a genuine Firebase ID token stored in `sessionStorage`, then navigates to `targetPath`.
 */
export async function signInAsDeployedFirebaseUser(
  page: Page,
  targetPath = '/',
): Promise<MintedFirebaseSession> {
  const config = loadDeployedE2eConfig();
  const session = await getDeployedFirebaseSession(config);

  await page.goto('/login', { waitUntil: 'networkidle' });
  await page.evaluate(
    ([key, token]) => {
      window.sessionStorage.setItem(key, token);
    },
    [SESSION_TOKEN_KEY, session.idToken] as const,
  );

  await page.goto(targetPath, { waitUntil: 'domcontentloaded' });
  await expect(page).not.toHaveURL(/\/login(\?|$)/);
  return session;
}
