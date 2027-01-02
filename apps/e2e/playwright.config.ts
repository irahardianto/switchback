import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';
import { resolveOptionalDeployedBaseUrl } from './tests/helpers/deployedConfig';

const CURRENT_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_APPS_DIR = path.resolve(CURRENT_DIR, '..');
const BACKEND_DIR = path.join(REPO_APPS_DIR, 'backend');
const FRONTEND_DIR = path.join(REPO_APPS_DIR, 'frontend');
const PREBUILT_BACKEND_BIN = path.join(BACKEND_DIR, 'target', 'debug', 'switchback-server');

function resolveCachedChromiumExecutable(): string | undefined {
  const override = process.env['PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH'];
  if (override && fs.existsSync(override)) {
    return override;
  }

  const cacheRoot =
    process.env['PLAYWRIGHT_BROWSERS_PATH'] || path.join(os.homedir(), '.cache', 'ms-playwright');
  if (!fs.existsSync(cacheRoot)) {
    return undefined;
  }

  const entries = fs.readdirSync(cacheRoot, { withFileTypes: true });
  const parseRevision = (name: string, prefix: string): number => {
    const raw = name.slice(prefix.length);
    const num = Number.parseInt(raw, 10);
    return Number.isFinite(num) ? num : -1;
  };

  const fullCandidates = entries
    .filter((entry) => entry.isDirectory() && entry.name.startsWith('chromium-'))
    .sort((a, b) => parseRevision(b.name, 'chromium-') - parseRevision(a.name, 'chromium-'));

  for (const dir of fullCandidates) {
    for (const sub of [
      path.join(cacheRoot, dir.name, 'chrome-linux64', 'chrome'),
      path.join(cacheRoot, dir.name, 'chrome-linux', 'chrome'),
    ]) {
      if (fs.existsSync(sub)) {
        return sub;
      }
    }
  }

  const shellCandidates = entries
    .filter((entry) => entry.isDirectory() && entry.name.startsWith('chromium_headless_shell-'))
    .sort(
      (a, b) =>
        parseRevision(b.name, 'chromium_headless_shell-') -
        parseRevision(a.name, 'chromium_headless_shell-'),
    );

  for (const dir of shellCandidates) {
    for (const sub of [
      path.join(cacheRoot, dir.name, 'chrome-headless-shell-linux64', 'chrome-headless-shell'),
      path.join(cacheRoot, dir.name, 'chrome-headless-shell-linux', 'chrome-headless-shell'),
    ]) {
      if (fs.existsSync(sub)) {
        return sub;
      }
    }
  }

  return undefined;
}

function resolveBackendCommand(): string {
  if (fs.existsSync(PREBUILT_BACKEND_BIN)) {
    return PREBUILT_BACKEND_BIN;
  }
  return 'cargo run -p switchback-server';
}

const isDeployedTarget = process.env['E2E_TARGET'] === 'deployed';
const useExternalServer =
  isDeployedTarget ||
  process.env['E2E_EXTERNAL_SERVER'] === '1' ||
  process.env['E2E_EXTERNAL_SERVER'] === 'true';
const chromiumExecutablePath = resolveCachedChromiumExecutable();
const baseURL = isDeployedTarget
  ? (resolveOptionalDeployedBaseUrl() ?? 'http://127.0.0.1:5173')
  : process.env['BASE_URL'] || 'http://127.0.0.1:5173';

export default defineConfig({
  testDir: isDeployedTarget ? './tests/deployed' : './tests',
  ...(isDeployedTarget ? {} : { testIgnore: ['**/deployed/**'] }),
  fullyParallel: false,
  workers: 1,
  forbidOnly: Boolean(process.env['CI']),
  retries: process.env['CI'] ? 1 : 0,
  timeout: isDeployedTarget ? 60_000 : 45_000,
  expect: {
    timeout: isDeployedTarget ? 15_000 : 10_000,
  },
  reporter: [['list'], ['html', { open: 'never' }]],

  use: {
    baseURL,
    trace: 'on-first-retry',
    screenshot: 'only-on-failure',
    video: 'retain-on-failure',
  },

  projects: [
    {
      name: isDeployedTarget ? 'deployed-chromium' : 'chromium',
      use: {
        ...devices['Desktop Chrome'],
        ...(chromiumExecutablePath
          ? {
              launchOptions: {
                executablePath: chromiumExecutablePath,
              },
            }
          : {}),
      },
    },
  ],

  ...(useExternalServer
    ? {}
    : {
        webServer: [
          {
            command: resolveBackendCommand(),
            cwd: BACKEND_DIR,
            url: 'http://127.0.0.1:8080/health',
            reuseExistingServer: false,
            timeout: 120_000,
            stdout: 'pipe',
            stderr: 'pipe',
            env: {
              APP_ENV: 'local',
              DEV_AUTH_BYPASS: 'true',
              STORAGE_MODE: 'memory',
              PROVIDER_MODE: 'mock',
              AI_MODE: 'mock',
              PORT: '8080',
              RATE_LIMIT_GENERAL_PER_MIN: '600',
              RATE_LIMIT_SYNC_PER_HOUR: '60',
              RATE_LIMIT_COACH_PER_MIN: '60',
            },
          },
          {
            command: 'pnpm dev --host 127.0.0.1 --port 5173 --strictPort',
            cwd: FRONTEND_DIR,
            url: 'http://127.0.0.1:5173',
            reuseExistingServer: false,
            timeout: 60_000,
            stdout: 'pipe',
            stderr: 'pipe',
            env: {
              VITE_API_MODE: 'backend',
            },
          },
        ],
      }),
});
