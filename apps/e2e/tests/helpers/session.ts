import { expect, type Page } from '@playwright/test';

export interface RuntimeErrorLog {
  readonly pageErrors: string[];
  readonly consoleErrors: string[];
  readonly httpFailures: string[];
}

/**
 * Attaches listeners for uncaught page exceptions and `console.error` messages.
 */
export function attachRuntimeErrorWatchers(page: Page): RuntimeErrorLog {
  const pageErrors: string[] = [];
  const consoleErrors: string[] = [];
  const httpFailures: string[] = [];

  page.on('pageerror', (err) => {
    pageErrors.push(err.message);
  });

  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      const loc = msg.location().url;
      consoleErrors.push(loc ? `${msg.text()} (${loc})` : msg.text());
    }
  });

  page.on('response', (res) => {
    if (res.status() >= 400) {
      httpFailures.push(`${res.status()} ${res.request().method()} ${res.url()}`);
    }
  });

  page.on('requestfailed', (req) => {
    const errorText = req.failure()?.errorText ?? 'unknown';
    if (errorText === 'net::ERR_ABORTED') {
      return;
    }
    httpFailures.push(`FAILED ${req.method()} ${req.url()} (${errorText})`);
  });

  return { pageErrors, consoleErrors, httpFailures };
}

/**
 * Asserts zero uncaught page exceptions and zero console errors were captured.
 */
export function expectZeroRuntimeErrors(log: RuntimeErrorLog): void {
  expect(log.pageErrors, `Uncaught page errors: ${log.pageErrors.join(' | ')}`).toEqual([]);
  expect(
    log.consoleErrors,
    `Console errors: ${log.consoleErrors.join(' | ')} | HTTP >=400: ${log.httpFailures.join(' | ')}`,
  ).toEqual([]);
}

/**
 * Stricter deployed-environment assertion: fails on any uncaught page error, console error,
 * or unexpected HTTP >=400 / failed network request (catches missing Firestore indexes,
 * silent 500s, auth regressions, and broken Hosting rewrites).
 */
export function expectZeroDeployedErrors(
  log: RuntimeErrorLog,
  options?: { readonly allowedHttpPatterns?: readonly RegExp[] },
): void {
  expectZeroRuntimeErrors(log);
  const allowed = options?.allowedHttpPatterns ?? [];
  const unexpectedHttp = log.httpFailures.filter(
    (entry) => !allowed.some((pattern) => pattern.test(entry)),
  );
  expect(
    unexpectedHttp,
    `Unexpected HTTP >=400 or failed requests: ${unexpectedHttp.join(' | ')}`,
  ).toEqual([]);
}

/**
 * Authenticates via Switchback's local Dev Sign-In flow and waits for the Today dashboard.
 */
export async function signInAsDevAthlete(page: Page): Promise<void> {
  await page.goto('/login');
  const devSignInButton = page.getByRole('button', { name: /Dev Sign-In/i });
  await expect(devSignInButton).toBeVisible();
  await devSignInButton.click();
  await expect(page).toHaveURL(/\/$/);
  await expect(devSignInButton).toBeHidden();
  await expect(page.getByRole('heading', { level: 1, name: /Good (morning|afternoon|evening),/i })).toBeVisible();
}
