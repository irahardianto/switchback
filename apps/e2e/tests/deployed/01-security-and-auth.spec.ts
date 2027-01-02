import { expect, test } from '@playwright/test';
import { loadDeployedE2eConfig } from '../helpers/deployedConfig';
import { signInAsDeployedFirebaseUser } from '../helpers/firebaseAuth';
import { attachRuntimeErrorWatchers, expectZeroDeployedErrors } from '../helpers/session';

const W3C_TRACEPARENT_RE = /^00-[0-9a-f]{32}-[0-9a-f]{16}-[0-9a-f]{2}$/;

test.describe('Deployed Security Posture & Firebase Authentication', () => {
  test('enforces fail-closed production auth, security headers, Firebase token verification, W3C tracing, and sign-out', async ({
    page,
    request,
  }) => {
    const config = loadDeployedE2eConfig();
    const errors = attachRuntimeErrorWatchers(page);

    // 1. Verify Hosting security headers & fail-closed public API posture
    const rootRes = await request.get('/');
    expect(rootRes.status()).toBe(200);
    const rootHeaders = rootRes.headers();
    expect(rootHeaders['strict-transport-security']).toContain('max-age=');
    expect(rootHeaders['x-content-type-options']).toBe('nosniff');
    expect(rootHeaders['x-frame-options']).toBe('DENY');
    expect(rootHeaders['content-security-policy']).toContain("default-src 'self'");
    expect(rootHeaders['content-security-policy']).toContain('https://*.run.app');

    const authConfigRes = await request.get('/api/v1/auth/config');
    expect(authConfigRes.status()).toBe(200);
    const authConfig = (await authConfigRes.json()) as {
      auth_mode: string;
      dev_login_enabled: boolean;
      firebase_project_id: string | null;
    };
    expect(authConfig.auth_mode).toBe('firebase');
    expect(authConfig.dev_login_enabled).toBe(false);
    expect(authConfig.firebase_project_id).toBe(config.firebaseProjectId);

    // Dev login must be disabled (404) outside local mode
    const devLoginRes = await request.post('/api/v1/auth/dev-login', { data: {} });
    expect(devLoginRes.status()).toBe(404);

    // Missing or spoofed local bearer token must fail closed with 401 RFC 7807 Problem Details
    const unauthMeRes = await request.get('/api/v1/auth/me');
    expect(unauthMeRes.status()).toBe(401);
    expect(unauthMeRes.headers()['content-type']).toContain('application/problem+json');
    expect(unauthMeRes.headers()['x-correlation-id']).toBeTruthy();

    const spoofedRes = await request.get('/api/v1/auth/me', {
      headers: { Authorization: 'Bearer dev-local-token' },
    });
    expect(spoofedRes.status()).toBe(401);

    // 2. Unauthenticated browser navigation redirects to /login with Google Sign-In only
    await page.goto('/plans');
    await expect(page).toHaveURL(/\/login\?redirect=(%2F|\/)plans$/);
    await expect(page.getByRole('button', { name: /Continue with Google/i })).toBeVisible();
    await expect(page.getByRole('button', { name: /Dev Sign-In/i })).toHaveCount(0);

    // 3. Track W3C traceparent & x-correlation-id across authenticated /api/v1/** traffic
    const observedTraceHeaders: Array<{
      url: string;
      status: number;
      traceparent: string | undefined;
      reqCorrelationId: string | undefined;
      resCorrelationId: string | undefined;
    }> = [];

    page.on('response', (response) => {
      const url = response.url();
      if (!url.includes('/api/v1/')) {
        return;
      }
      const reqHeaders = response.request().headers();
      const resHeaders = response.headers();
      observedTraceHeaders.push({
        url,
        status: response.status(),
        traceparent: reqHeaders['traceparent'],
        reqCorrelationId: reqHeaders['x-correlation-id'],
        resCorrelationId: resHeaders['x-correlation-id'],
      });
    });

    // 4. Sign in using genuine keyless RS256 Firebase ID token for the isolated E2E account
    const session = await signInAsDeployedFirebaseUser(page, '/');
    await expect(page).toHaveURL(/\/$/);
    await expect(
      page.getByRole('heading', { level: 1, name: /Good (morning|afternoon|evening),/i }),
    ).toBeVisible();

    // Confirm /api/v1/auth/me works end-to-end with the verified E2E Firebase identity
    const meRes = await request.get('/api/v1/auth/me', {
      headers: { Authorization: `Bearer ${session.idToken}` },
    });
    expect(meRes.status()).toBe(200);
    const meBody = (await meRes.json()) as { uid: string; email: string; auth_mode: string };
    expect(meBody.uid).toBe(config.firebaseUid);
    expect(meBody.email).toBe(config.firebaseEmail);
    expect(meBody.auth_mode).toBe('firebase');

    // Keep scheduled cron sync disabled for the synthetic E2E user
    const disableCronRes = await request.patch('/api/v1/auth/settings', {
      headers: { Authorization: `Bearer ${session.idToken}` },
      data: { auto_sync_enabled: false },
    });
    expect(disableCronRes.status()).toBe(200);

    // Verify W3C traceparent and echoed x-correlation-id through Firebase Hosting -> Cloud Run
    expect(observedTraceHeaders.length).toBeGreaterThan(0);
    for (const entry of observedTraceHeaders) {
      expect(entry.traceparent, `Missing/invalid traceparent for ${entry.url}`).toMatch(
        W3C_TRACEPARENT_RE,
      );
      expect(entry.reqCorrelationId, `Missing request x-correlation-id for ${entry.url}`).toBeTruthy();
      expect(
        entry.resCorrelationId,
        `Echoed x-correlation-id mismatch for ${entry.url}`,
      ).toBe(entry.reqCorrelationId);
    }

    // 5. Sign out clears sessionStorage and re-enforces protected route redirect
    await page.getByRole('button', { name: 'Sign out' }).click();
    await expect(page).toHaveURL(/\/login$/);
    await expect(page.getByRole('button', { name: /Continue with Google/i })).toBeVisible();

    await page.goto('/');
    await expect(page).toHaveURL(/\/login/);

    expectZeroDeployedErrors(errors);
  });
});
