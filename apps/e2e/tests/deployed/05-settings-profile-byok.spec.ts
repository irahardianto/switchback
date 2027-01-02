import { expect, test } from '@playwright/test';
import { signInAsDeployedFirebaseUser } from '../helpers/firebaseAuth';
import { attachRuntimeErrorWatchers, expectZeroDeployedErrors } from '../helpers/session';

const SYNTHETIC_DEPLOYED_GARMIN_KEY = 'test-deployed-e2e-garmin-key-9876';

test.describe('Deployed Settings Persistence & AES-256-GCM BYOK Vault (Firestore + Secret Manager)', () => {
  test('persists metric toggles, sync cadence, and encrypted BYOK key lifecycle across reloads with write-only DOM invariants', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);

    await signInAsDeployedFirebaseUser(page, '/settings');
    await expect(page).toHaveURL(/\/settings$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();

    // 1. Toggle Daily Steps visibility, save, reload, verify persisted, then restore
    const stepsSwitch = page.getByRole('switch', { name: /Daily Steps/i });
    await expect(stepsSwitch).toBeVisible();
    const initialChecked = (await stepsSwitch.getAttribute('aria-checked')) === 'true';

    await stepsSwitch.click();
    const saveTogglesPromise = page.waitForResponse(
      (res) => res.url().endsWith('/api/v1/auth/toggles') && res.request().method() === 'PUT',
    );
    await page.getByRole('button', { name: 'Save Visibility' }).click();
    expect((await saveTogglesPromise).status()).toBe(200);
    await expect(page.getByText('Visibility settings updated')).toBeVisible();

    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
    await expect(page.getByRole('switch', { name: /Daily Steps/i })).toHaveAttribute(
      'aria-checked',
      String(!initialChecked),
    );

    // Restore original toggle state
    await page.getByRole('switch', { name: /Daily Steps/i }).click();
    const restoreTogglesPromise = page.waitForResponse(
      (res) => res.url().endsWith('/api/v1/auth/toggles') && res.request().method() === 'PUT',
    );
    await page.getByRole('button', { name: 'Save Visibility' }).click();
    expect((await restoreTogglesPromise).status()).toBe(200);

    // 2. Update Morning Readiness Sync time, verify reload persistence, then restore 04:00
    const morningInput = page.getByLabel('Morning Readiness Sync');
    await expect(morningInput).toBeVisible();
    await morningInput.fill('04:30');
    const saveSchedulePromise = page.waitForResponse(
      (res) => res.url().endsWith('/api/v1/auth/settings') && res.request().method() === 'PATCH',
    );
    await page.getByRole('button', { name: 'Save Schedule' }).click();
    expect((await saveSchedulePromise).status()).toBe(200);
    await expect(page.getByText('Sync schedule updated')).toBeVisible();

    await page.reload();
    await expect(page.getByLabel('Morning Readiness Sync')).toHaveValue('04:30');

    await page.getByLabel('Morning Readiness Sync').fill('04:00');
    const restoreSchedulePromise = page.waitForResponse(
      (res) => res.url().endsWith('/api/v1/auth/settings') && res.request().method() === 'PATCH',
    );
    await page.getByRole('button', { name: 'Save Schedule' }).click();
    expect((await restoreSchedulePromise).status()).toBe(200);

    // 3. Save synthetic BYOK key (exercises live Secret Manager MASTER_KEK_BASE64 + AES-256-GCM)
    const garminSlot = page.getByTestId('byok-slot-garmin_personal_api');
    await expect(garminSlot).toBeVisible();
    await garminSlot.getByRole('button', { name: /Add Key|Rotate Key/i }).click();

    const keyForm = page.getByTestId('byok-form-garmin_personal_api');
    await expect(keyForm).toBeVisible();
    await keyForm.getByLabel(/API Key \(write-only\)/i).fill(SYNTHETIC_DEPLOYED_GARMIN_KEY);
    await keyForm.getByLabel('Label (optional)').fill('Deployed E2E Synthetic Key');

    const saveKeyPromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/auth/api-keys/garmin_personal_api') &&
        res.request().method() === 'PUT',
    );
    await keyForm.getByRole('button', { name: /Save Key/i }).click();
    expect((await saveKeyPromise).status()).toBe(200);

    // Write-only DOM invariant: form closes, masked suffix shown, plaintext absent everywhere
    await expect(keyForm).toBeHidden();
    await expect(garminSlot.locator('.sb-key-slot__mask')).toHaveText('••••9876');
    const bodyText = await page.locator('body').innerText();
    expect(bodyText).not.toContain(SYNTHETIC_DEPLOYED_GARMIN_KEY);

    // Reload and confirm encrypted metadata persisted in real Firestore
    await page.reload();
    const reloadedSlot = page.getByTestId('byok-slot-garmin_personal_api');
    await expect(reloadedSlot.locator('.sb-key-slot__mask')).toHaveText('••••9876');

    // Re-open Rotate Key to verify input is blank (write-only invariant)
    await reloadedSlot.getByRole('button', { name: 'Rotate Key' }).click();
    await expect(
      page.getByTestId('byok-form-garmin_personal_api').getByLabel(/API Key \(write-only\)/i),
    ).toHaveValue('');
    await page
      .getByTestId('byok-form-garmin_personal_api')
      .getByRole('button', { name: 'Cancel' })
      .click();

    // Delete the synthetic key so the E2E account stays clean with no fake credentials
    await reloadedSlot.getByRole('button', { name: /Delete .* key/i }).click();
    const removeModal = page.getByRole('dialog', { name: 'Remove API Key' });
    await expect(removeModal).toBeVisible();

    const deleteKeyPromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/auth/api-keys/garmin_personal_api') &&
        res.request().method() === 'DELETE',
    );
    await removeModal.getByRole('button', { name: 'Remove Key' }).click();
    expect((await deleteKeyPromise).status()).toBe(204);
    await expect(removeModal).toBeHidden();
    await expect(reloadedSlot.getByText('Not configured')).toBeVisible();

    expectZeroDeployedErrors(errors);
  });
});
