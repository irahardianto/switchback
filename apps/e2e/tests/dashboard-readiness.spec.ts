import { expect, test } from '@playwright/test';
import {
  attachRuntimeErrorWatchers,
  expectZeroRuntimeErrors,
  signInAsDevAthlete,
} from './helpers/session';

test.describe('Dashboard, Theme Persistence, Manual Sync & Readiness Life Events', () => {
  test('renders readiness hero + telemetry, persists dark mode, triggers Sync Now, and manages travel life event', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);

    await signInAsDevAthlete(page);

    // 1. Readiness hero signal + CTL/ATL/TSB + telemetry grid
    await expect(page.getByText('Daily Readiness', { exact: true })).toBeVisible();
    const readinessHero = page.getByRole('region', { name: /Daily readiness/i });
    await expect(readinessHero.getByText('/ 100')).toBeVisible();
    await expect(readinessHero.getByText('CTL', { exact: true })).toBeVisible();
    await expect(readinessHero.getByText('ATL', { exact: true })).toBeVisible();
    await expect(readinessHero.getByText('TSB', { exact: true })).toBeVisible();
    await expect(page.getByText('HRV (7d vs 30d)')).toBeVisible();
    await expect(page.getByText('Resting HR')).toBeVisible();

    // 2. Light (#FAF9F6) <-> Dark mode toggle & reload persistence
    const html = page.locator('html');
    await expect(html).not.toHaveClass(/\bdark\b/);
    const lightBg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    expect(lightBg).toBe('rgb(250, 249, 246)');

    const topbar = page.locator('header.sb-topbar');
    await topbar.getByRole('button', { name: 'Theme: Light (switch to Dark)' }).click();
    await expect(html).toHaveClass(/\bdark\b/);
    const darkBg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    expect(darkBg).not.toBe('rgb(250, 249, 246)');

    await page.reload();
    await expect(
      page.getByRole('heading', { level: 1, name: /Good (morning|afternoon|evening),/i }),
    ).toBeVisible();
    await expect(html).toHaveClass(/\bdark\b/);

    // Restore light theme (#FAF9F6) cleanly: Dark -> System -> Light
    await topbar.getByRole('button', { name: 'Theme: Dark (switch to System)' }).click();
    await topbar.getByRole('button', { name: 'Theme: System (switch to Light)' }).click();
    await expect(html).toHaveClass(/\blight\b/);
    const restoredLightBg = await page.evaluate(
      () => getComputedStyle(document.body).backgroundColor,
    );
    expect(restoredLightBg).toBe('rgb(250, 249, 246)');

    // 3. Manual "Sync Now" trigger updates sync status
    const syncButton = page
      .locator('main')
      .getByRole('button', { name: 'Sync Garmin telemetry now' });
    const syncResponsePromise = page.waitForResponse(
      (res) => res.url().endsWith('/api/v1/sync') && res.request().method() === 'POST',
    );
    await syncButton.click();
    const syncResponse = await syncResponsePromise;
    expect(syncResponse.status()).toBe(200);
    await expect(page.getByText('Garmin sync completed')).toBeVisible();
    await expect(page.locator('main').getByText(/Last sync/i)).toBeVisible();

    // 4. Navigate to /readiness, create a travel life event, verify rendered, then delete it
    await page.getByRole('navigation', { name: 'Main navigation' }).getByRole('link', { name: 'Readiness' }).click();
    await expect(page).toHaveURL(/\/readiness$/);
    await expect(page.getByRole('navigation', { name: 'Main navigation' })).toHaveCount(1);
    await expect(page.getByRole('heading', { level: 1, name: 'Readiness & Recovery' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Life Events Log' })).toBeVisible();

    await page
      .locator('.sb-readiness__header')
      .getByRole('button', { name: 'Log Life Event' })
      .click();

    const dialog = page.getByRole('dialog', { name: 'Log Life Event' });
    await expect(dialog).toBeVisible();

    const eventTitle = 'E2E Ski Camp Red-Eye Travel';
    await dialog.getByLabel('Category').selectOption('travel');
    await dialog.getByLabel('Impact Severity').selectOption('moderate');
    await dialog.getByLabel('Summary Title').fill(eventTitle);
    await dialog.getByLabel('Context Notes').fill('Overnight travel and altitude adjustment.');

    const createEventPromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/readiness/life-events') && res.request().method() === 'POST',
    );
    await dialog.getByRole('button', { name: 'Log Life Event' }).click();
    const createEventRes = await createEventPromise;
    expect(createEventRes.status()).toBe(201);

    await expect(dialog).toBeHidden();
    await expect(page.getByRole('heading', { level: 3, name: eventTitle })).toBeVisible();

    const deleteEventPromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/v1/readiness/life-events/') && res.request().method() === 'DELETE',
    );
    await page.getByRole('button', { name: `Delete ${eventTitle}` }).click();
    const deleteEventRes = await deleteEventPromise;
    expect(deleteEventRes.status()).toBe(204);
    await expect(page.getByRole('heading', { level: 3, name: eventTitle })).toBeHidden();

    expectZeroRuntimeErrors(errors);
  });
});
