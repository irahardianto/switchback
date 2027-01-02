import { expect, test } from '@playwright/test';
import { signInAsDeployedFirebaseUser } from '../helpers/firebaseAuth';
import { attachRuntimeErrorWatchers, expectZeroDeployedErrors } from '../helpers/session';
import { buildSyntheticFitBuffer } from '../helpers/syntheticFit';

test.describe('Deployed Activities Feed, Sport Filters & Real FIT Upload (Firestore)', () => {
  test('filters activities by sport, uploads a genuine binary .fit file, and renders persisted detail zones & streams', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);
    const runId = Date.now().toString(36);
    const activityName = `Deployed E2E FIT Run ${runId}`;

    await signInAsDeployedFirebaseUser(page, '/activities');
    await expect(page).toHaveURL(/\/activities$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Activities' })).toBeVisible();

    // 1. Upload a spec-valid binary .fit file through the live Upload FIT modal
    await page.locator('.sb-activities-hdr').getByRole('button', { name: 'Upload FIT' }).click();
    const modal = page.getByRole('dialog', { name: /Upload.*FIT/i });
    await expect(modal).toBeVisible();

    const fitBuffer = buildSyntheticFitBuffer(60);
    await modal.locator('input[type="file"]').setInputFiles({
      name: `e2e-${runId}.fit`,
      mimeType: 'application/octet-stream',
      buffer: fitBuffer,
    });

    const nameInput = modal.getByLabel(/Activity Name/i);
    if (await nameInput.isVisible()) {
      await nameInput.fill(activityName);
    }

    const uploadPromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/v1/telemetry/activities/upload-fit') &&
        res.request().method() === 'POST',
    );
    await modal.getByRole('button', { name: /Upload|Import/i }).click();
    const uploadRes = await uploadPromise;
    expect(uploadRes.status()).toBe(201);
    const created = (await uploadRes.json()) as { activity_id: string; name: string };
    expect(created.activity_id).toBeTruthy();

    await expect(modal).toBeHidden();
    await expect(page.getByText('FIT activity imported')).toBeVisible();

    // 2. Test sport filter (exercises real Firestore sport_category + started_at composite index)
    const sportFilterGroup = page.getByRole('group', { name: 'Filter by sport' });
    const filterPromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/v1/telemetry/activities') &&
        res.url().includes('sport=running') &&
        res.request().method() === 'GET',
    );
    await sportFilterGroup.getByRole('button', { name: 'Running' }).click();
    expect((await filterPromise).status()).toBe(200);

    // 3. Reload and navigate into the newly persisted activity detail view
    await page.goto(`/activities/${encodeURIComponent(created.activity_id)}`);
    await expect(page).toHaveURL(new RegExp(`/activities/${created.activity_id}$`));
    await expect(page.getByRole('heading', { level: 1, name: created.name })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Time in Zones' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Telemetry Streams' })).toBeVisible();
    await expect(page.locator('.sb-stream-panel__canvas canvas').first()).toBeVisible();

    expectZeroDeployedErrors(errors);
  });
});
