import { expect, type Page, type Route } from '@playwright/test';

const SYNC_API_PATH = '/api/v1/sync';
const ACTIVITIES_API_PATH = '/api/v1/telemetry/activities';
const DEV_AUTH_HEADER = { Authorization: 'Bearer dev-local-token' } as const;
const MAX_ACTIVITY_SCAN_PAGES = 10;

interface Deferred<T> {
  readonly promise: Promise<T>;
  readonly resolve: (value: T) => void;
}

function createDeferred<T>(): Deferred<T> {
  let resolveFn!: (value: T) => void;
  const promise = new Promise<T>((resolve) => {
    resolveFn = resolve;
  });
  return { promise, resolve: resolveFn };
}

/** Handle for deterministically pausing the first `POST /api/v1/sync` call in flight. */
export interface SyncPostGate {
  /** Resolves once the first matching `POST /api/v1/sync` request is paused in flight. */
  waitUntilIntercepted(): Promise<void>;
  /** Releases the held request to the real backend and removes the route interceptor. */
  releaseAndWaitForResponse(): Promise<number>;
  /** Guarantees the held request is released and the route handler is removed. */
  dispose(): Promise<void>;
}

function isPostSyncUrl(rawUrl: string, method: string): boolean {
  if (method !== 'POST') {
    return false;
  }
  try {
    return new URL(rawUrl).pathname === SYNC_API_PATH;
  } catch {
    return false;
  }
}

/**
 * Installs a single-shot interceptor that holds only the first `POST /api/v1/sync`
 * request so tests can deterministically inspect the active progress UI and click Pause
 * before forwarding the request to the real Rust backend.
 */
export async function createSyncPostGate(page: Page): Promise<SyncPostGate> {
  const arrived = createDeferred<void>();
  const release = createDeferred<void>();
  let intercepted = false;
  let released = false;
  let disposed = false;

  const handler = async (route: Route): Promise<void> => {
    const request = route.request();
    if (intercepted || !isPostSyncUrl(request.url(), request.method())) {
      await route.continue();
      return;
    }
    intercepted = true;
    arrived.resolve();
    await release.promise;
    await route.continue();
  };

  await page.route(`**${SYNC_API_PATH}`, handler);

  const releaseGate = (): void => {
    if (!released) {
      released = true;
      release.resolve();
    }
  };

  return {
    async waitUntilIntercepted(): Promise<void> {
      await arrived.promise;
    },
    async releaseAndWaitForResponse(): Promise<number> {
      const responsePromise = page.waitForResponse((res) =>
        isPostSyncUrl(res.url(), res.request().method()),
      );
      releaseGate();
      const response = await responsePromise;
      await page.unroute(`**${SYNC_API_PATH}`, handler);
      disposed = true;
      return response.status();
    },
    async dispose(): Promise<void> {
      releaseGate();
      if (!disposed) {
        disposed = true;
        await page.unroute(`**${SYNC_API_PATH}`, handler);
      }
    },
  };
}

/** Minimal summary fields needed to pick an unparsed provider-synced historical activity. */
export interface UnparsedActivityTarget {
  readonly activity_id: string;
  readonly name: string;
  readonly source: string;
  readonly local_date: string;
  readonly fit_parsed: boolean;
}

interface ActivitiesPagePayload {
  readonly items?: readonly UnparsedActivityTarget[];
  readonly next_cursor?: string | null;
  readonly has_more?: boolean;
}

/**
 * Scans paginated `GET /api/v1/telemetry/activities` results to locate the oldest
 * provider-synced activity whose FIT archive has not been parsed yet (`fit_parsed === false`).
 */
export async function findUnparsedProviderActivity(page: Page): Promise<UnparsedActivityTarget> {
  let cursor: string | null = null;
  let oldestCandidate: UnparsedActivityTarget | null = null;

  for (let pageIndex = 0; pageIndex < MAX_ACTIVITY_SCAN_PAGES; pageIndex += 1) {
    const query = new URLSearchParams({ limit: '100' });
    if (cursor) {
      query.set('cursor', cursor);
    }

    const res = await page.request.get(`${ACTIVITIES_API_PATH}?${query.toString()}`, {
      headers: DEV_AUTH_HEADER,
    });
    expect(res.status(), `Failed to list activities on page ${pageIndex + 1}`).toBe(200);

    const payload = (await res.json()) as ActivitiesPagePayload;
    const items = payload.items ?? [];
    for (const item of items) {
      const isProviderActivity = item.source !== 'manual' && item.source !== 'fit_upload';
      if (!item.fit_parsed && isProviderActivity) {
        if (!oldestCandidate || item.local_date < oldestCandidate.local_date) {
          oldestCandidate = item;
        }
      }
    }

    if (!payload.has_more || !payload.next_cursor) {
      break;
    }
    cursor = payload.next_cursor;
  }

  if (!oldestCandidate) {
    throw new Error('Expected at least one unparsed provider activity after historical backfill.');
  }
  return oldestCandidate;
}

/** Asserts that rendered telemetry text never exposes `NaN` or `Infinity`. */
export function assertNoInvalidNumbers(text: string, label: string): void {
  expect(text, `${label} rendered invalid numeric token`).not.toMatch(/\b(NaN|Infinity)\b/);
}
