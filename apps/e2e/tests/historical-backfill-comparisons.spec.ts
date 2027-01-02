import { expect, test } from '@playwright/test';
import {
  assertNoInvalidNumbers,
  createSyncPostGate,
  findUnparsedProviderActivity,
} from './helpers/backfill';
import {
  attachRuntimeErrorWatchers,
  expectZeroRuntimeErrors,
  signInAsDevAthlete,
} from './helpers/session';

const MULTI_YEAR_QUICK_PROMPT = 'Compare my fitness & volume vs last year';

test.describe('Progressive Historical Backfill, Lazy FIT Parsing & Period Comparisons', () => {
  test('imports history with pause/resume/stop controls, hydrates lazy FIT telemetry, renders MoM/YoY comparisons, updates AI Coach context, and fits mobile 390px', async ({
    page,
  }) => {
    test.setTimeout(90_000);
    const errors = attachRuntimeErrorWatchers(page);

    await signInAsDevAthlete(page);

    // 1. Deep-link to /settings#data-sync and verify privacy-first 42-day default + horizon picker
    await page.goto('/settings#data-sync');
    await expect(page).toHaveURL(/\/settings#data-sync$/);

    const dataSyncHeading = page.getByRole('heading', { level: 2, name: 'Data & Sync' });
    await expect(dataSyncHeading).toBeVisible();
    await expect(dataSyncHeading).toBeInViewport();

    const dataSyncCard = page.locator('#data-sync');
    await expect(dataSyncCard.getByText(/42-day default covers daily readiness/i)).toBeVisible();

    const horizonGroup = dataSyncCard.getByRole('radiogroup', {
      name: 'Historical import horizon',
    });
    await expect(horizonGroup).toBeVisible();
    for (const label of ['42d Default', '90 Days', '1 Year', '3 Years', '5 Years']) {
      await expect(horizonGroup.getByRole('radio', { name: new RegExp(`^${label}`) })).toBeVisible();
    }

    const autoContinueSwitch = dataSyncCard.getByRole('switch', {
      name: /Auto-continue in background/i,
    });
    await expect(autoContinueSwitch).toBeVisible();
    await expect(autoContinueSwitch).toHaveAttribute('aria-checked', 'true');
    await autoContinueSwitch.click();
    await expect(autoContinueSwitch).toHaveAttribute('aria-checked', 'false');
    await autoContinueSwitch.click();
    await expect(autoContinueSwitch).toHaveAttribute('aria-checked', 'true');

    // Start 1 Year backfill while gating the first chunk to deterministically test live progress + Pause/Resume
    await horizonGroup.getByRole('radio', { name: '1 Year' }).click();
    await expect(
      dataSyncCard.getByText(/Summary metrics first · FIT streams fetched on demand/i),
    ).toBeVisible();

    const oneYearGate = await createSyncPostGate(page);
    try {
      const configurePromise = page.waitForResponse(
        (res) =>
          res.url().endsWith('/api/v1/sync/backfill') && res.request().method() === 'POST',
      );
      await dataSyncCard.getByRole('button', { name: 'Import 1 Year' }).click();
      expect((await configurePromise).status()).toBe(200);

      await oneYearGate.waitUntilIntercepted();

      const progressRegion = dataSyncCard.getByRole('region', {
        name: 'Historical import progress',
      });
      await expect(progressRegion).toBeVisible();
      await expect(progressRegion.getByText('Importing 1 Year')).toBeVisible();
      await expect(
        progressRegion.getByRole('progressbar', { name: 'Historical data import progress' }),
      ).toBeVisible();
      await expect(progressRegion.getByRole('button', { name: 'Stop' })).toBeVisible();

      const pausePromise = page.waitForResponse(
        (res) =>
          res.url().endsWith('/api/v1/sync/backfill') && res.request().method() === 'PATCH',
      );
      await progressRegion.getByRole('button', { name: 'Pause' }).click();
      const pauseRes = await pausePromise;
      expect(pauseRes.status()).toBe(200);
      expect(((await pauseRes.json()) as { status: string }).status).toBe('paused');

      // Release held chunk and await backend completion so sync_locks/current is free before Resume
      expect(await oneYearGate.releaseAndWaitForResponse()).toBe(200);
      await expect(progressRegion.getByText('Import paused')).toBeVisible();
      await expect(progressRegion.getByRole('button', { name: 'Resume Import' })).toBeVisible();
      const status1y = await page.request.get('/api/v1/sync/status', {
        headers: { Authorization: 'Bearer dev-local-token' },
      });
      expect(status1y.status()).toBe(200);
      expect(
        ((await status1y.json()) as { backfill?: { status?: string } | null }).backfill?.status,
      ).toBe('paused');
    } finally {
      await oneYearGate.dispose();
    }

    // Resume 1 Year backfill and let all remaining real-backend chunks run to completion
    const resumePromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/sync/backfill') && res.request().method() === 'PATCH',
    );
    await dataSyncCard.getByRole('button', { name: 'Resume Import' }).click();
    const resumeRes = await resumePromise;
    expect(resumeRes.status()).toBe(200);
    expect(((await resumeRes.json()) as { status: string }).status).toBe('in_progress');

    const completionRegion = dataSyncCard.getByRole('region', {
      name: 'Historical import complete',
    });
    await expect(completionRegion).toBeVisible({ timeout: 30_000 });
    await expect(completionRegion.getByText(/Imported 1 Year/i)).toBeVisible();
    await expect(completionRegion.getByRole('link', { name: /View MoM & YoY/i })).toBeVisible();
    await expect(completionRegion.getByRole('link', { name: /Ask AI Coach/i })).toBeVisible();

    // Persist "Auto-continue in background" toggle change via PATCH /api/v1/sync/backfill
    const disableAssistPromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/sync/backfill') && res.request().method() === 'PATCH',
    );
    await autoContinueSwitch.click();
    expect((await disableAssistPromise).status()).toBe(200);
    await expect(autoContinueSwitch).toHaveAttribute('aria-checked', 'false');

    const enableAssistPromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/sync/backfill') && res.request().method() === 'PATCH',
    );
    await autoContinueSwitch.click();
    expect((await enableAssistPromise).status()).toBe(200);
    await expect(autoContinueSwitch).toHaveAttribute('aria-checked', 'true');

    // Verify Pause -> Dashboard resumable pill -> Stop confirmation modal flow on 3 Years
    await horizonGroup.getByRole('radio', { name: '3 Years' }).click();
    const threeYearGate = await createSyncPostGate(page);
    try {
      const configure3yPromise = page.waitForResponse(
        (res) =>
          res.url().endsWith('/api/v1/sync/backfill') && res.request().method() === 'POST',
      );
      await dataSyncCard.getByRole('button', { name: 'Import 3 Years' }).click();
      expect((await configure3yPromise).status()).toBe(200);

      await threeYearGate.waitUntilIntercepted();
      const progress3y = dataSyncCard.getByRole('region', { name: 'Historical import progress' });
      await expect(progress3y.getByText('Importing 3 Years')).toBeVisible();

      const pause3yPromise = page.waitForResponse(
        (res) =>
          res.url().endsWith('/api/v1/sync/backfill') && res.request().method() === 'PATCH',
      );
      await progress3y.getByRole('button', { name: 'Pause' }).click();
      expect((await pause3yPromise).status()).toBe(200);
      expect(await threeYearGate.releaseAndWaitForResponse()).toBe(200);
      await expect(progress3y.getByText('Import paused')).toBeVisible();
      const status3y = await page.request.get('/api/v1/sync/status', {
        headers: { Authorization: 'Bearer dev-local-token' },
      });
      expect(status3y.status()).toBe(200);
      expect(
        ((await status3y.json()) as { backfill?: { status?: string } | null }).backfill?.status,
      ).toBe('paused');
    } finally {
      await threeYearGate.dispose();
    }

    // Confirm paused state surfaces as a calm resumable link on Today and deep-links back
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'Today' })
      .click();
    await expect(page).toHaveURL(/\/$/);
    const resumePill = page.locator('main').getByRole('link', { name: /Import paused/i });
    await expect(resumePill).toBeVisible();
    await resumePill.click();
    await expect(page).toHaveURL(/\/settings#data-sync$/);

    const pausedPanel = page
      .locator('#data-sync')
      .getByRole('region', { name: 'Historical import progress' });
    await expect(pausedPanel.getByText('Import paused')).toBeVisible();

    // Open Stop confirmation modal, verify Keep Importing leaves state intact, then Stop Import
    await pausedPanel.getByRole('button', { name: 'Stop' }).click();
    const stopDialog = page.getByRole('dialog', { name: 'Stop historical import?' });
    await expect(stopDialog).toBeVisible();
    await stopDialog.getByRole('button', { name: 'Keep Importing' }).click();
    await expect(stopDialog).toBeHidden();
    await expect(pausedPanel.getByText('Import paused')).toBeVisible();

    await pausedPanel.getByRole('button', { name: 'Stop' }).click();
    await expect(stopDialog).toBeVisible();
    const cancelPromise = page.waitForResponse(
      (res) =>
        res.url().endsWith('/api/v1/sync/backfill') && res.request().method() === 'PATCH',
    );
    await stopDialog.getByRole('button', { name: 'Stop Import' }).click();
    const cancelRes = await cancelPromise;
    expect(cancelRes.status()).toBe(200);
    expect(((await cancelRes.json()) as { status: string }).status).toBe('cancelled');
    await expect(stopDialog).toBeHidden();
    await expect(pausedPanel).toBeHidden();

    // 2. Lazy On-Demand FIT Parsing on an older unparsed historical activity
    const target = await findUnparsedProviderActivity(page);
    const encodedId = encodeURIComponent(target.activity_id);

    const detailPromise = page.waitForResponse(
      (res) =>
        new URL(res.url()).pathname === `/api/v1/telemetry/activities/${encodedId}` &&
        res.request().method() === 'GET',
    );
    const parseFitPromise = page.waitForResponse(
      (res) =>
        new URL(res.url()).pathname === `/api/v1/telemetry/activities/${encodedId}/parse-fit` &&
        res.request().method() === 'POST',
    );
    const streamsPromise = page.waitForResponse(
      (res) =>
        new URL(res.url()).pathname === `/api/v1/telemetry/activities/${encodedId}/streams` &&
        res.request().method() === 'GET',
    );

    await page.goto(`/activities/${encodedId}`);
    const detailRes = await detailPromise;
    expect(detailRes.status()).toBe(200);
    expect(((await detailRes.json()) as { fit_parsed: boolean }).fit_parsed).toBe(false);

    const detailHeader = page.locator('header.sb-act-detail-hdr');
    await expect(detailHeader.getByRole('heading', { level: 1, name: target.name })).toBeVisible();
    await expect(detailHeader.getByText('Duration', { exact: true })).toBeVisible();
    await expect(detailHeader.getByText('Avg Heart Rate', { exact: true })).toBeVisible();
    await expect(detailHeader.getByText('Training Load', { exact: true })).toBeVisible();

    const parseFitRes = await parseFitPromise;
    expect(parseFitRes.status()).toBe(200);
    const parsedBody = (await parseFitRes.json()) as {
      fit_parsed: boolean;
      has_streams: boolean;
    };
    expect(parsedBody.fit_parsed).toBe(true);
    expect(parsedBody.has_streams).toBe(true);
    expect((await streamsPromise).status()).toBe(200);

    await expect(detailHeader.getByText('FIT Parsed', { exact: true })).toBeVisible();
    await expect(detailHeader.getByText('Duration', { exact: true })).toBeVisible();
    await expect(detailHeader.getByText('Avg Heart Rate', { exact: true })).toBeVisible();
    await expect(detailHeader.getByText('Training Load', { exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Telemetry Streams' })).toBeVisible();
    await expect(page.locator('.sb-stream-panel__canvas canvas').first()).toBeVisible();
    await expect(page.getByText(/no continuous telemetry channels/i)).toHaveCount(0);
    await expect(page.getByRole('heading', { level: 2, name: 'Time in Zones' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Laps & Splits' })).toBeVisible();

    // 3. Deterministic MoM & YoY Comparisons inside /readiness
    await page
      .getByRole('navigation', { name: 'Main navigation' })
      .getByRole('link', { name: 'Readiness' })
      .click();
    await expect(page).toHaveURL(/\/readiness$/);

    const comparisonsResPromise = page.waitForResponse(
      (res) =>
        new URL(res.url()).pathname === '/api/v1/telemetry/comparisons' &&
        res.request().method() === 'GET',
    );
    await page.getByRole('tab', { name: 'MoM & YoY' }).click();
    await expect(page).toHaveURL(/\/readiness\?view=comparisons$/);
    const comparisonsRes = await comparisonsResPromise;
    expect(comparisonsRes.status()).toBe(200);
    const comparisonsBody = (await comparisonsRes.json()) as {
      coverage: { total_activities: number; years_covered: number[] };
    };
    expect(comparisonsBody.coverage.total_activities).toBeGreaterThan(0);
    expect(comparisonsBody.coverage.years_covered.length).toBeGreaterThanOrEqual(2);

    const kpiSection = page.getByRole('region', {
      name: 'Month-over-Month and Year-over-Year KPIs',
    });
    const kpiCards = kpiSection.locator('.sb-cmp-card');
    await expect(kpiCards).toHaveCount(6);
    await expect(kpiSection.locator('.font-telemetry').first()).toBeVisible();
    assertNoInvalidNumbers(await kpiSection.innerText(), 'MoM & YoY KPI grid');

    // Switch YtdComparisonChart modes and verify Show data table toggle
    const chartModeGroup = page.getByRole('radiogroup', { name: 'Comparison chart mode' });
    await expect(page.locator('.sb-ytd-canvas canvas')).toBeVisible();

    const annualVolumeRadio = chartModeGroup.getByRole('radio', { name: 'Annual Volume' });
    await annualVolumeRadio.click();
    await expect(annualVolumeRadio).toHaveAttribute('aria-checked', 'true');
    await expect(page.locator('.sb-ytd-canvas canvas')).toBeVisible();

    const benchmarksRadio = chartModeGroup.getByRole('radio', { name: 'Benchmarks' });
    await benchmarksRadio.click();
    await expect(benchmarksRadio).toHaveAttribute('aria-checked', 'true');
    await expect(page.getByRole('radiogroup', { name: 'Benchmark metric' })).toBeVisible();
    await expect(page.locator('.sb-ytd-canvas canvas')).toBeVisible();

    const bySportRadio = chartModeGroup.getByRole('radio', { name: 'By Sport (YTD)' });
    await bySportRadio.click();
    await expect(bySportRadio).toHaveAttribute('aria-checked', 'true');

    await page.getByRole('button', { name: 'Show data table' }).click();
    await expect(page.getByRole('button', { name: 'Hide data table' })).toHaveAttribute(
      'aria-expanded',
      'true',
    );
    const chartTableRows = page.locator('.sb-ytd-table tbody tr');
    expect(await chartTableRows.count()).toBeGreaterThan(0);
    assertNoInvalidNumbers(await page.locator('.sb-ytd-table').innerText(), 'YTD chart data table');

    // Verify desktop AnnualComparisonTable rows
    const annualRows = page.locator('.sb-annual-table tbody tr');
    expect(await annualRows.count()).toBeGreaterThan(0);
    assertNoInvalidNumbers(
      await page.locator('.sb-annual-table').innerText(),
      'Annual comparison table',
    );

    // Test Month Stepper (< / >)
    const monthGroup = page.getByRole('group', { name: 'Reference month' });
    const monthLabel = monthGroup.locator('.sb-month-stepper__label');
    const initialMonth = (await monthLabel.innerText()).trim();
    const prevMonthBtn = monthGroup.getByRole('button', { name: 'Previous month' });
    const nextMonthBtn = monthGroup.getByRole('button', { name: 'Next month' });
    await expect(nextMonthBtn).toBeDisabled();

    const prevMonthResPromise = page.waitForResponse(
      (res) =>
        new URL(res.url()).pathname === '/api/v1/telemetry/comparisons' &&
        res.url().includes('as_of_date=') &&
        res.request().method() === 'GET',
    );
    await prevMonthBtn.click();
    expect((await prevMonthResPromise).status()).toBe(200);
    await expect(monthLabel).not.toHaveText(initialMonth);
    await expect(nextMonthBtn).toBeEnabled();

    const nextMonthResPromise = page.waitForResponse(
      (res) =>
        new URL(res.url()).pathname === '/api/v1/telemetry/comparisons' &&
        res.url().includes('as_of_date=') &&
        res.request().method() === 'GET',
    );
    await nextMonthBtn.click();
    expect((await nextMonthResPromise).status()).toBe(200);
    await expect(monthLabel).toHaveText(initialMonth);
    await expect(nextMonthBtn).toBeDisabled();

    // Direct deep-link check for /readiness?view=comparisons
    await page.goto('/readiness?view=comparisons');
    await expect(page.getByRole('tab', { name: 'MoM & YoY' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expect(kpiCards).toHaveCount(6);

    // 4. AI Coach history context chip & multi-year quick prompt
    await page.goto('/coach');
    await expect(page.getByRole('heading', { level: 1, name: 'AI Coach' })).toBeVisible();

    const historyChip = page.locator('.sb-coach-hist').first();
    await expect(historyChip).toBeVisible();
    await expect(historyChip).toContainText(/History:\s*1y synced/i);
    await expect(historyChip).toContainText(/activities/i);
    await expect(historyChip.getByRole('link', { name: /Expand/i })).toHaveCount(0);

    await page.getByRole('button', { name: 'New Chat' }).click();
    const firstQuickPrompt = page.locator('.sb-composer__chips button').first();
    await expect(firstQuickPrompt).toHaveText(MULTI_YEAR_QUICK_PROMPT);

    const coachSsePromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/v1/coach/conversations/') &&
        res.url().endsWith('/messages') &&
        res.request().method() === 'POST',
    );
    await firstQuickPrompt.click();
    expect((await coachSsePromise).status()).toBe(200);

    const thread = page.getByRole('log');
    await expect(thread.getByText(MULTI_YEAR_QUICK_PROMPT)).toBeVisible();
    await expect(thread.locator('.stream-caret')).toBeHidden();
    await expect(thread.getByRole('article', { name: 'AI Coach reply' }).first()).toBeVisible();

    // 5. Responsive Mobile Check (390x844) with strict <= clientWidth + 1 overflow guard
    await page.setViewportSize({ width: 390, height: 844 });

    await page.goto('/settings#data-sync');
    await expect(page.getByRole('heading', { level: 2, name: 'Data & Sync' })).toBeVisible();
    await expect(
      page.locator('#data-sync').getByRole('radiogroup', { name: 'Historical import horizon' }),
    ).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Mobile quick navigation' })).toBeVisible();
    const settingsMetrics = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      clientWidth: document.documentElement.clientWidth,
    }));
    expect(
      settingsMetrics.scrollWidth,
      `Horizontal overflow on /settings#data-sync at 390x844: scrollWidth=${settingsMetrics.scrollWidth}, clientWidth=${settingsMetrics.clientWidth}`,
    ).toBeLessThanOrEqual(settingsMetrics.clientWidth + 1);

    await page.goto('/readiness?view=comparisons');
    await expect(page.getByRole('tab', { name: 'MoM & YoY' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expect(page.locator('.sb-annual-mcards')).toBeVisible();
    const comparisonsMetrics = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      clientWidth: document.documentElement.clientWidth,
    }));
    expect(
      comparisonsMetrics.scrollWidth,
      `Horizontal overflow on /readiness?view=comparisons at 390x844: scrollWidth=${comparisonsMetrics.scrollWidth}, clientWidth=${comparisonsMetrics.clientWidth}`,
    ).toBeLessThanOrEqual(comparisonsMetrics.clientWidth + 1);

    expectZeroRuntimeErrors(errors);
  });
});
