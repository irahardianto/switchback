import { expect, test } from '@playwright/test';
import {
  attachRuntimeErrorWatchers,
  expectZeroRuntimeErrors,
  signInAsDevAthlete,
} from './helpers/session';

const CORE_ROUTES = [
  { path: '/', heading: /Good (morning|afternoon|evening),/i },
  { path: '/readiness', heading: 'Readiness & Recovery' },
  { path: '/plans', heading: 'Training Plans' },
  { path: '/proposals', heading: 'Proposals' },
  { path: '/activities', heading: 'Activities' },
  { path: '/coach', heading: 'AI Coach' },
  { path: '/glossary', heading: 'Training Glossary' },
  { path: '/settings', heading: 'Settings' },
] as const;

const VIEWPORTS = [
  { name: 'desktop', width: 1440, height: 900 },
  { name: 'mobile', width: 390, height: 844 },
] as const;

test.describe('Responsive Layout & Zero Overflow Verification', () => {
  test('renders all core routes cleanly at desktop (1440x900) and mobile (390x844) with zero overflow or console errors', async ({
    page,
  }) => {
    const errors = attachRuntimeErrorWatchers(page);

    await signInAsDevAthlete(page);

    for (const vp of VIEWPORTS) {
      await page.setViewportSize({ width: vp.width, height: vp.height });

      for (const route of CORE_ROUTES) {
        await page.goto(route.path);
        await expect(page.getByRole('heading', { level: 1, name: route.heading })).toBeVisible();

        if (vp.name === 'mobile') {
          await expect(page.getByRole('navigation', { name: 'Mobile quick navigation' })).toBeVisible();
        }

        const metrics = await page.evaluate(() => ({
          scrollWidth: document.documentElement.scrollWidth,
          clientWidth: document.documentElement.clientWidth,
        }));

        expect(
          metrics.scrollWidth,
          `Horizontal overflow on ${route.path} at ${vp.name} (${vp.width}x${vp.height}): scrollWidth=${metrics.scrollWidth}, clientWidth=${metrics.clientWidth}`,
        ).toBeLessThanOrEqual(metrics.clientWidth + 2);
      }
    }

    expectZeroRuntimeErrors(errors);
  });
});
