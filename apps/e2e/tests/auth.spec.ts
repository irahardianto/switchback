import { expect, test } from '@playwright/test';
import { attachRuntimeErrorWatchers, expectZeroRuntimeErrors } from './helpers/session';

const W3C_TRACEPARENT_RE = /^00-[0-9a-f]{32}-[0-9a-f]{16}-[0-9a-f]{2}$/;

test.describe('Authentication & Tracing Headers', () => {
  test('redirects unauthenticated users, completes dev sign-in with W3C traceparent and x-correlation-id, and signs out', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);

    const observedTraceHeaders: Array<{
      url: string;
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
        traceparent: reqHeaders['traceparent'],
        reqCorrelationId: reqHeaders['x-correlation-id'],
        resCorrelationId: resHeaders['x-correlation-id'],
      });
    });

    // 1. Unauthenticated visit to protected root redirects to /login
    await page.goto('/');
    await expect(page).toHaveURL(/\/login(\?redirect=%2F)?$/);

    const devSignInButton = page.getByRole('button', { name: /Dev Sign-In/i });
    await expect(devSignInButton).toBeVisible();

    // 2. Sign in via dev bypass and wait for Today dashboard
    await devSignInButton.click();
    await expect(page).toHaveURL(/\/$/);
    await expect(
      page.getByRole('heading', { level: 1, name: /Good (morning|afternoon|evening),/i }),
    ).toBeVisible();
    await expect(page.getByText('Daily Readiness', { exact: true })).toBeVisible();

    // 3. Verify W3C traceparent & echoed x-correlation-id on /api/v1/** traffic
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

    // 4. Sign out from sidebar and verify return to /login + protected route guard
    await page.getByRole('button', { name: 'Sign out' }).click();
    await expect(page).toHaveURL(/\/login$/);
    await expect(page.getByRole('button', { name: /Dev Sign-In/i })).toBeVisible();

    await page.goto('/');
    await expect(page).toHaveURL(/\/login/);

    expectZeroRuntimeErrors(errors);
  });
});
