import { expect, test } from '@playwright/test';
import { signInAsDeployedFirebaseUser } from '../helpers/firebaseAuth';
import { attachRuntimeErrorWatchers, expectZeroDeployedErrors } from '../helpers/session';

const CORE_ROUTES = [
  { path: '/', navName: 'Today', heading: /Good (morning|afternoon|evening),/i },
  { path: '/readiness', navName: 'Readiness', heading: 'Readiness & Recovery' },
  { path: '/plans', navName: 'Plans', heading: 'Training Plans' },
  { path: '/proposals', navName: 'Proposals', heading: 'Proposals' },
  { path: '/activities', navName: 'Activities', heading: 'Activities' },
  { path: '/coach', navName: 'AI Coach', heading: 'AI Coach' },
  { path: '/settings', navName: 'Settings', heading: 'Settings' },
] as const;

const MOBILE_QUICK_ROUTES = [
  { navName: 'Today', heading: /Good (morning|afternoon|evening),/i },
  { navName: 'Readiness', heading: 'Readiness & Recovery' },
  { navName: 'Plans', heading: 'Training Plans' },
  { navName: 'Activities', heading: 'Activities' },
  { navName: 'Coach', heading: 'AI Coach' },
] as const;

test.describe('Deployed AI Coach Drawer & Full Responsive Route Sweep', () => {
  test('opens Coach drawer cleanly and renders every route at desktop and mobile viewports with zero overflow or errors', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);

    await signInAsDeployedFirebaseUser(page, '/');

    // 1. Open and close the docked Coach drawer from the Dashboard TopBar
    const toggleCoachButton = page.locator('header.sb-topbar').getByRole('button', { name: /Coach/i });
    await toggleCoachButton.click();

    const drawer = page.locator('#switchback-coach-drawer');
    await expect(drawer).toBeVisible();
    await expect(drawer.getByLabel('Message Switchback Coach')).toBeVisible();

    await page.getByRole('button', { name: 'Close AI Coach drawer' }).click();
    await expect(drawer).toBeHidden();

    // 2. Desktop (1440x900) SPA navigation across all 7 core routes
    await page.setViewportSize({ width: 1440, height: 900 });
    const mainNav = page.getByRole('navigation', { name: 'Main navigation' });
    for (const route of CORE_ROUTES) {
      await expect(mainNav).toHaveCount(1);
      await mainNav.getByRole('link', { name: route.navName }).click();
      await expect(page.getByRole('heading', { level: 1, name: route.heading })).toBeVisible();
      await expect(mainNav).toHaveCount(1);

      const metrics = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        clientWidth: document.documentElement.clientWidth,
      }));
      expect(
        metrics.scrollWidth,
        `Horizontal overflow on ${route.path} at desktop (1440x900): scrollWidth=${metrics.scrollWidth}, clientWidth=${metrics.clientWidth}`,
      ).toBeLessThanOrEqual(metrics.clientWidth + 2);
    }

    // 3. Mobile (390x844) navigation via mobile quick nav bar
    await page.setViewportSize({ width: 390, height: 844 });
    const mobileNav = page.getByRole('navigation', { name: 'Mobile quick navigation' });
    await expect(mobileNav).toHaveCount(1);
    await expect(mobileNav).toBeVisible();

    for (const route of MOBILE_QUICK_ROUTES) {
      await expect(mobileNav).toHaveCount(1);
      await mobileNav.getByRole('link', { name: route.navName }).click();
      await expect(page.getByRole('heading', { level: 1, name: route.heading })).toBeVisible();
      await expect(mobileNav).toHaveCount(1);

      const metrics = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        clientWidth: document.documentElement.clientWidth,
      }));
      expect(
        metrics.scrollWidth,
        `Horizontal overflow on mobile (${route.navName}, 390x844): scrollWidth=${metrics.scrollWidth}, clientWidth=${metrics.clientWidth}`,
      ).toBeLessThanOrEqual(metrics.clientWidth + 2);
    }

    expectZeroDeployedErrors(errors);
  });
});
