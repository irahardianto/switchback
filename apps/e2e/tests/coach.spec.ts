import { expect, test } from '@playwright/test';
import {
  attachRuntimeErrorWatchers,
  expectZeroRuntimeErrors,
  signInAsDevAthlete,
} from './helpers/session';

test.describe('AI Coach Drawer & SSE Streaming Experience', () => {
  test('opens docked CoachDrawer from Dashboard, streams SSE reply on /coach with tool chip, proposal card, and safe YouTube form cue link', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);

    await signInAsDevAthlete(page);

    // 1. Open docked CoachDrawer from Dashboard TopBar and close it cleanly
    const toggleCoachButton = page.locator('header.sb-topbar').getByRole('button', { name: /Coach/i });
    await toggleCoachButton.click();

    const drawer = page.locator('#switchback-coach-drawer');
    await expect(drawer).toBeVisible();
    await expect(drawer.getByLabel('Message Switchback Coach')).toBeVisible();

    await page.getByRole('button', { name: 'Close AI Coach drawer' }).click();
    await expect(drawer).toBeHidden();

    // 2. Navigate to /coach and start a fresh thread
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'AI Coach' })
      .click();
    await expect(page).toHaveURL(/\/coach$/);
    await expect(page.getByRole('heading', { level: 1, name: 'AI Coach' })).toBeVisible();

    await page.getByRole('button', { name: 'New Chat' }).click();
    const composer = page.getByLabel('Message Switchback Coach');
    await expect(composer).toBeVisible();

    const prompt = "Can you swap today's threshold run for easy Z2 and give me a glute activation drill?";
    await composer.fill(prompt);

    const ssePromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/v1/coach/conversations/') &&
        res.url().endsWith('/messages') &&
        res.request().method() === 'POST',
    );
    await page.getByRole('button', { name: 'Send message' }).click();
    const sseRes = await ssePromise;
    expect(sseRes.status()).toBe(200);

    // 3. Verify streamed response text, tool call chip, inline proposal card, and safe YouTube form cue link
    const thread = page.getByRole('log');
    await expect(thread.getByText(/Easy Zone 2/i).first()).toBeVisible();

    await expect(thread.locator('.sb-tool-pill').first()).toBeVisible();

    const inlineProposal = thread.locator('.sb-inline-prop').first();
    await expect(inlineProposal).toBeVisible();
    await expect(inlineProposal.getByRole('button', { name: 'Accept Adaptation' })).toBeVisible();

    const formCueCard = thread.locator('.sb-form-cue').first();
    await expect(formCueCard).toBeVisible();
    const youtubeLink = formCueCard.locator('a.sb-form-cue__link');
    await expect(youtubeLink).toBeVisible();
    await expect(youtubeLink).toHaveAttribute(
      'href',
      /^https:\/\/www\.youtube\.com\/results\?search_query=/,
    );
    await expect(youtubeLink).toHaveAttribute('target', '_blank');
    await expect(youtubeLink).toHaveAttribute('rel', 'noopener noreferrer');

    // Confirm streaming caret cleared when SSE done event completed
    await expect(thread.locator('.stream-caret')).toBeHidden();

    expectZeroRuntimeErrors(errors);
  });
});
