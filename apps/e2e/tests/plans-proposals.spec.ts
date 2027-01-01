import { expect, test } from '@playwright/test';
import {
  attachRuntimeErrorWatchers,
  expectZeroRuntimeErrors,
  signInAsDevAthlete,
} from './helpers/session';

test.describe('Training Plans & Adaptive Proposals', () => {
  test('verifies parallel plans and schedule conflict, creates an ongoing plan, and accepts a proposal persistently', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);

    await signInAsDevAthlete(page);

    // 1. Navigate to /plans and verify Primary + Supporting plans & schedule conflict
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'Plans' })
      .click();
    await expect(page).toHaveURL(/\/plans$/);
    await expect(page.getByRole('navigation', { name: 'Main navigation' })).toHaveCount(1);
    await expect(page.getByRole('heading', { level: 1, name: 'Training Plans' })).toBeVisible();

    const plansGrid = page.locator('.sb-plans-grid');
    await expect(
      plansGrid.getByRole('heading', { level: 3, name: 'Spring Half Marathon — Sub 1:45' }),
    ).toBeVisible();
    await expect(
      plansGrid.getByRole('heading', { level: 3, name: 'Durability & Base Strength' }),
    ).toBeVisible();

    await expect(
      page.getByRole('heading', { level: 2, name: 'Unified Weekly Schedule' }),
    ).toBeVisible();
    await expect(page.getByText(/conflict day/i)).toBeVisible();

    // 2. Create a new ongoing plan and verify it renders (then clean up)
    const ongoingPlanTitle = 'E2E Ongoing Aerobic Durability';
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
    const createPlanRes = await createPlanPromise;
    expect(createPlanRes.status()).toBe(201);

    await expect(modal).toBeHidden();
    await expect(plansGrid.getByRole('heading', { level: 3, name: ongoingPlanTitle })).toBeVisible();

    // Clean up created plan so seed state stays tidy
    await page.getByRole('button', { name: `Delete ${ongoingPlanTitle}` }).click();
    const deleteModal = page.getByRole('dialog', { name: 'Delete Training Plan' });
    await expect(deleteModal).toBeVisible();
    const deletePlanPromise = page.waitForResponse(
      (res) => res.url().includes('/api/v1/plans/') && res.request().method() === 'DELETE',
    );
    await deleteModal.getByRole('button', { name: 'Delete Plan' }).click();
    expect((await deletePlanPromise).status()).toBe(204);
    await expect(plansGrid.getByRole('heading', { level: 3, name: ongoingPlanTitle })).toBeHidden();

    // 3. Navigate to /proposals, verify situational brief + diff card, Accept (1-click), reload
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'Proposals' })
      .click();
    await expect(page).toHaveURL(/\/proposals$/);
    await expect(page.getByRole('navigation', { name: 'Main navigation' })).toHaveCount(1);
    await expect(page.getByRole('heading', { level: 1, name: 'Proposals' })).toBeVisible();

    await expect(
      page.getByRole('heading', { level: 2, name: 'Active Recovery & Plan Triage' }),
    ).toBeVisible();

    const firstDiffCard = page.locator('article.sb-diff-card').first();
    await expect(firstDiffCard).toBeVisible();
    const acceptedTitle = (await firstDiffCard.locator('.sb-diff-card__title').textContent())?.trim();
    expect(acceptedTitle).toBeTruthy();

    await expect(firstDiffCard.getByText('Before', { exact: true }).first()).toBeVisible();
    await expect(firstDiffCard.getByText('After', { exact: true }).first()).toBeVisible();

    const acceptPromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/v1/proposals/') &&
        res.url().endsWith('/accept') &&
        res.request().method() === 'POST',
    );
    await firstDiffCard.getByRole('button', { name: 'Accept Adaptation' }).click();
    expect((await acceptPromise).status()).toBe(200);
    await expect(page.getByText('Adaptation applied')).toBeVisible();

    // Reload and confirm accepted status persists under Accepted tab
    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'Proposals' })).toBeVisible();
    await page.getByRole('tab', { name: /Accepted/i }).click();

    const acceptedCard = page
      .locator('article.sb-diff-card')
      .filter({ hasText: acceptedTitle ?? '' })
      .first();
    await expect(acceptedCard).toBeVisible();
    await expect(acceptedCard.getByText('Applied', { exact: true })).toBeVisible();

    expectZeroRuntimeErrors(errors);
  });
});
