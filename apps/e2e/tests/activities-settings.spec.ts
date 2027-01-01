import { expect, test } from '@playwright/test';
import {
  attachRuntimeErrorWatchers,
  expectZeroRuntimeErrors,
  signInAsDevAthlete,
} from './helpers/session';

const SYNTHETIC_TEST_GARMIN_KEY = 'test-fake-garmin-key-9876';

test.describe('Activities Detail & Settings BYOK Vault', () => {
  test('filters activities, inspects zones & stream charts, updates toggles/cadence, and stores write-only masked BYOK key', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);

    await signInAsDevAthlete(page);

    // 1. Navigate to /activities and filter by sport
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'Activities' })
      .click();
    await expect(page).toHaveURL(/\/activities$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Activities' })).toBeVisible();

    const sportFilterGroup = page.getByRole('group', { name: 'Filter by sport' });
    const filterPromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/v1/telemetry/activities') &&
        res.url().includes('sport=running') &&
        res.request().method() === 'GET',
    );
    await sportFilterGroup.getByRole('button', { name: 'Running' }).click();
    expect((await filterPromise).status()).toBe(200);

    // 2. Click into activity detail and verify HR/Power zones & stream chart canvas
    const flagshipLink = page
      .locator('.sb-act-feed__desktop')
      .getByRole('link', { name: /Morning Table Mesa Threshold/i });
    await expect(flagshipLink).toBeVisible();
    await flagshipLink.click();

    await expect(page).toHaveURL(/\/activities\/17823400123$/);
    await expect(
      page.getByRole('heading', { level: 1, name: 'Morning Table Mesa Threshold' }),
    ).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Time in Zones' })).toBeVisible();
    await expect(page.getByText('Z1', { exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Telemetry Streams' })).toBeVisible();
    await expect(page.locator('.sb-stream-panel__canvas canvas').first()).toBeVisible();

    // 3. Navigate to /settings
    await expect(page.getByRole('navigation', { name: 'Main navigation' })).toHaveCount(1);
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'Settings' })
      .click();
    await expect(page).toHaveURL(/\/settings$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();

    // 4. Toggle metric visibility
    const stepsSwitch = page.getByRole('switch', { name: /Daily Steps/i });
    await expect(stepsSwitch).toBeVisible();
    await stepsSwitch.click();
    const saveTogglesPromise = page.waitForResponse(
      (res) => res.url().endsWith('/api/v1/auth/toggles') && res.request().method() === 'PUT',
    );
    await page.getByRole('button', { name: 'Save Visibility' }).click();
    expect((await saveTogglesPromise).status()).toBe(200);
    await expect(page.getByText('Visibility settings updated')).toBeVisible();

    // 5. Update sync cadence
    const morningInput = page.getByLabel('Morning Readiness Sync');
    await morningInput.fill('04:30');
    const saveSettingsPromise = page.waitForResponse(
      (res) => res.url().endsWith('/api/v1/auth/settings') && res.request().method() === 'PATCH',
    );
    await page.getByRole('button', { name: 'Save Schedule' }).click();
    expect((await saveSettingsPromise).status()).toBe(200);
    await expect(page.getByText('Sync schedule updated')).toBeVisible();

    // 6. Save a synthetic BYOK key and verify write-only clearing + masked suffix only
    const garminSlot = page.getByTestId('byok-slot-garmin_personal_api');
    await expect(garminSlot).toBeVisible();
    await garminSlot.getByRole('button', { name: /Add Key|Rotate Key/i }).click();

    const keyForm = page.getByTestId('byok-form-garmin_personal_api');
    await expect(keyForm).toBeVisible();
    await keyForm.getByLabel(/API Key \(write-only\)/i).fill(SYNTHETIC_TEST_GARMIN_KEY);
    await keyForm.getByLabel('Label (optional)').fill('Synthetic E2E Key');

    const saveKeyPromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/auth/api-keys/garmin_personal_api') &&
        res.request().method() === 'PUT',
    );
    await keyForm.getByRole('button', { name: /Save Key/i }).click();
    expect((await saveKeyPromise).status()).toBe(200);

    // Input form closes & input never retains plaintext anywhere in DOM
    await expect(keyForm).toBeHidden();
    await expect(garminSlot.locator('.sb-key-slot__mask')).toHaveText('••••9876');
    const bodyText = await page.locator('body').innerText();
    expect(bodyText).not.toContain(SYNTHETIC_TEST_GARMIN_KEY);

    // Re-opening editor confirms input is empty (write-only invariant)
    await garminSlot.getByRole('button', { name: 'Rotate Key' }).click();
    await expect(
      page.getByTestId('byok-form-garmin_personal_api').getByLabel(/API Key \(write-only\)/i),
    ).toHaveValue('');
    await page.getByTestId('byok-form-garmin_personal_api').getByRole('button', { name: 'Cancel' }).click();

    // Reload and verify masked suffix persists cleanly
    await page.reload();
    await expect(page.getByTestId('byok-slot-garmin_personal_api').locator('.sb-key-slot__mask')).toHaveText(
      '••••9876',
    );

    expectZeroRuntimeErrors(errors);
  });
});
