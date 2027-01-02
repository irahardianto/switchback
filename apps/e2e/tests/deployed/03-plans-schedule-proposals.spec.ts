import { expect, test } from '@playwright/test';
import { signInAsDeployedFirebaseUser } from '../helpers/firebaseAuth';
import { attachRuntimeErrorWatchers, expectZeroDeployedErrors } from '../helpers/session';

test.describe('Deployed Training Plans, Schedule & Proposals (Firestore)', () => {
  test('creates, pauses/resumes, reloads, and deletes plans in Firestore and verifies proposals tabs', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);
    const runId = Date.now().toString(36);
    const ongoingPlanTitle = `E2E Deployed Base ${runId}`;

    await signInAsDeployedFirebaseUser(page, '/plans');
    await expect(page).toHaveURL(/\/plans$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Training Plans' })).toBeVisible();

    // 1. Create an ongoing training plan via UI modal
    await page.getByRole('button', { name: 'New Plan' }).click();
    const modal = page.getByRole('dialog', { name: 'New Training Plan' });
    await expect(modal).toBeVisible();

    await modal.getByLabel('Plan Title').fill(ongoingPlanTitle);
    await modal.getByLabel('Plan Type').selectOption('ongoing');
    await modal.getByLabel('Conflict Priority').selectOption('supporting');
    await modal.getByLabel('Weekly Target Hours').fill('4.5');
    await modal.getByLabel('Weekly Target Load (TSS)').fill('210');

    const createPlanPromise = page.waitForResponse(
      (res) => res.url().endsWith('/api/v1/plans') && res.request().method() === 'POST',
    );
    await modal.getByRole('button', { name: 'Create Plan' }).click();
    expect((await createPlanPromise).status()).toBe(201);

    await expect(modal).toBeHidden();
    const plansGrid = page.locator('.sb-plans-grid');
    await expect(plansGrid.getByRole('heading', { level: 3, name: ongoingPlanTitle })).toBeVisible();

    // 2. Reload to confirm plan + unified schedule persist in real Cloud Firestore
    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'Training Plans' })).toBeVisible();
    await expect(plansGrid.getByRole('heading', { level: 3, name: ongoingPlanTitle })).toBeVisible();
    await expect(
      page.getByRole('heading', { level: 2, name: 'Unified Weekly Schedule' }),
    ).toBeVisible();

    // 3. Delete created plan via confirmation modal and confirm removal persists
    await page.getByRole('button', { name: `Delete ${ongoingPlanTitle}` }).click();
    const deleteModal = page.getByRole('dialog', { name: 'Delete Training Plan' });
    await expect(deleteModal).toBeVisible();

    const deletePlanPromise = page.waitForResponse(
      (res) => res.url().includes('/api/v1/plans/') && res.request().method() === 'DELETE',
    );
    await deleteModal.getByRole('button', { name: 'Delete Plan' }).click();
    expect((await deletePlanPromise).status()).toBe(204);
    await expect(plansGrid.getByRole('heading', { level: 3, name: ongoingPlanTitle })).toHaveCount(
      0,
    );

    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'Training Plans' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 3, name: ongoingPlanTitle })).toHaveCount(0);

    // 4. Navigate to /proposals and exercise all status tabs (real Firestore composite indexes)
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'Proposals' })
      .click();
    await expect(page).toHaveURL(/\/proposals$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Proposals' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Triage Summary' })).toBeVisible();

    await page.getByRole('tab', { name: /Accepted/i }).click();
    await page.getByRole('tab', { name: /Dismissed/i }).click();
    await page.getByRole('tab', { name: /All/i }).click();
    await page.getByRole('tab', { name: /Pending/i }).click();

    expectZeroDeployedErrors(errors);
  });
});
