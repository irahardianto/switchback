import { expect, test } from '@playwright/test';
import { signInAsDeployedFirebaseUser } from '../helpers/firebaseAuth';
import { attachRuntimeErrorWatchers, expectZeroDeployedErrors } from '../helpers/session';

test.describe('Deployed Dashboard, Theme Persistence & Readiness Life Events (Firestore)', () => {
  test('loads Today dashboard, persists dark mode across reload, switches readiness windows, and CRUDs a life event persistently in Firestore', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);
    const runId = Date.now().toString(36);
    const eventTitle = `Deployed E2E Travel ${runId}`;

    await signInAsDeployedFirebaseUser(page, '/');

    // 1. Today dashboard renders greeting cleanly with zero broken API calls
    await expect(
      page.getByRole('heading', { level: 1, name: /Good (morning|afternoon|evening),/i }),
    ).toBeVisible();

    // Wait for initial dashboard requests to settle before toggling theme
    await expect(page.locator('.sb-dash')).toBeVisible();

    // 2. Light (#FAF9F6) <-> Dark mode toggle & reload persistence
    const html = page.locator('html');
    const topbar = page.locator('header.sb-topbar');

    // Normalize to Light first in case prior browser state differed
    if (await html.evaluate((el) => el.classList.contains('dark'))) {
      await topbar.getByRole('button', { name: /Theme: Dark/i }).click();
      await topbar.getByRole('button', { name: /Theme: System/i }).click();
    }
    await expect(html).not.toHaveClass(/\bdark\b/);
    const lightBg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    expect(lightBg).toBe('rgb(250, 249, 246)');

    await topbar.getByRole('button', { name: 'Theme: Light (switch to Dark)' }).click();
    await expect(html).toHaveClass(/\bdark\b/);
    const darkBg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    expect(darkBg).not.toBe('rgb(250, 249, 246)');

    await page.reload();
    await expect(
      page.getByRole('heading', { level: 1, name: /Good (morning|afternoon|evening),/i }),
    ).toBeVisible();
    await expect(html).toHaveClass(/\bdark\b/);

    // Restore Light theme cleanly: Dark -> System -> Light
    await topbar.getByRole('button', { name: 'Theme: Dark (switch to System)' }).click();
    await topbar.getByRole('button', { name: 'Theme: System (switch to Light)' }).click();
    await expect(html).toHaveClass(/\blight\b/);
    const restoredLightBg = await page.evaluate(
      () => getComputedStyle(document.body).backgroundColor,
    );
    expect(restoredLightBg).toBe('rgb(250, 249, 246)');

    // 3. Navigate to /readiness and exercise real Firestore trend window queries (7d, 90d, 30d)
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'Readiness' })
      .click();
    await expect(page).toHaveURL(/\/readiness$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Readiness & Recovery' })).toBeVisible();

    const trends7dPromise = page.waitForResponse(
      (res) => res.url().includes('/api/v1/readiness/trends') && res.url().includes('days=7'),
    );
    await page.getByRole('radio', { name: '7d' }).click();
    expect((await trends7dPromise).status()).toBe(200);

    const trends90dPromise = page.waitForResponse(
      (res) => res.url().includes('/api/v1/readiness/trends') && res.url().includes('days=90'),
    );
    await page.getByRole('radio', { name: '90d' }).click();
    expect((await trends90dPromise).status()).toBe(200);

    const trends30dPromise = page.waitForResponse(
      (res) => res.url().includes('/api/v1/readiness/trends') && res.url().includes('days=30'),
    );
    await page.getByRole('radio', { name: '30d' }).click();
    expect((await trends30dPromise).status()).toBe(200);

    // 4. Create a Life Event, verify Firestore persistence across reload, then delete it cleanly
    await page
      .locator('.sb-readiness__header')
      .getByRole('button', { name: 'Log Life Event' })
      .click();

    const dialog = page.getByRole('dialog', { name: 'Log Life Event' });
    await expect(dialog).toBeVisible();

    await dialog.getByLabel('Category').selectOption('travel');
    await dialog.getByLabel('Impact Severity').selectOption('moderate');
    await dialog.getByLabel('Summary Title').fill(eventTitle);
    await dialog.getByLabel('Context Notes').fill('Deployed E2E Firestore persistence check.');

    const createEventPromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/readiness/life-events') && res.request().method() === 'POST',
    );
    await dialog.getByRole('button', { name: 'Log Life Event' }).click();
    expect((await createEventPromise).status()).toBe(201);

    await expect(dialog).toBeHidden();
    await expect(page.getByRole('heading', { level: 3, name: eventTitle })).toBeVisible();

    // Reload to prove real Cloud Firestore persistence
    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'Readiness & Recovery' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 3, name: eventTitle })).toBeVisible();

    // Clean up life event and confirm deletion persists
    const deleteEventPromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/v1/readiness/life-events/') &&
        res.request().method() === 'DELETE',
    );
    await page.getByRole('button', { name: `Delete ${eventTitle}` }).click();
    expect((await deleteEventPromise).status()).toBe(204);
    await expect(page.getByRole('heading', { level: 3, name: eventTitle })).toBeHidden();

    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'Readiness & Recovery' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 3, name: eventTitle })).toHaveCount(0);

    expectZeroDeployedErrors(errors);
  });
});
