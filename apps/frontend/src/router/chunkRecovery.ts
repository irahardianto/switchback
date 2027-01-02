import { sanitizeRedirectPath } from './redirect';

const CHUNK_RELOAD_KEY_PREFIX = 'switchback-chunk-reload:';

const CHUNK_ERROR_PATTERNS: readonly RegExp[] = [
  /failed to fetch dynamically imported module/i,
  /importing a module script failed/i,
  /error loading dynamically imported module/i,
  /expected a javascript-or-wasm module script/i,
  /loading chunk [^\s]+ failed/i,
];

function buildGuardKey(safePath: string): string {
  const withoutHash = safePath.split('#')[0] || '/';
  return `${CHUNK_RELOAD_KEY_PREFIX}${withoutHash}`;
}

/**
 * Pure check determining whether an error is caused by a stale hashed JS chunk
 * after a new frontend deployment replaced asset filenames on Firebase Hosting.
 */
export function isStaleChunkError(err: unknown): boolean {
  const message = err instanceof Error ? err.message : typeof err === 'string' ? err : '';
  return CHUNK_ERROR_PATTERNS.some((pattern) => pattern.test(message));
}

export interface ChunkRecoveryAdapter {
  readonly getStorageItem: (key: string) => string | null;
  readonly setStorageItem: (key: string, value: string) => void;
  readonly navigate: (targetPath: string) => void;
}

function createBrowserAdapter(): ChunkRecoveryAdapter {
  return {
    getStorageItem(key: string): string | null {
      try {
        return typeof window !== 'undefined' ? window.sessionStorage.getItem(key) : null;
      } catch {
        return null;
      }
    },
    setStorageItem(key: string, value: string): void {
      try {
        if (typeof window !== 'undefined') {
          window.sessionStorage.setItem(key, value);
        }
      } catch {
        // Ignore storage errors in restricted browsing contexts.
      }
    },
    navigate(targetPath: string): void {
      if (typeof window !== 'undefined') {
        window.location.assign(targetPath);
      }
    },
  };
}

/**
 * Recovers from a stale lazy-loaded chunk error after a deployment by issuing a single
 * guarded full-page reload to `targetPath`. Uses `sessionStorage` to guarantee at most
 * one reload per path so genuine network failures never loop.
 *
 * @returns `true` if a recovery reload was triggered, `false` otherwise.
 */
export function recoverFromStaleChunkError(
  err: unknown,
  targetPath: string,
  adapter: ChunkRecoveryAdapter = createBrowserAdapter(),
): boolean {
  if (!isStaleChunkError(err)) {
    return false;
  }
  const safePath = sanitizeRedirectPath(targetPath);
  const guardKey = buildGuardKey(safePath);
  if (adapter.getStorageItem(guardKey) === '1') {
    return false;
  }
  adapter.setStorageItem(guardKey, '1');
  adapter.navigate(safePath);
  return true;
}

/** Clears any stale-chunk reload guard once the route renders cleanly. */
export function clearStaleChunkGuard(path: string, removeItem?: (key: string) => void): void {
  const safePath = sanitizeRedirectPath(path);
  const guardKey = buildGuardKey(safePath);
  try {
    if (removeItem) {
      removeItem(guardKey);
    } else if (typeof window !== 'undefined') {
      window.sessionStorage.removeItem(guardKey);
    }
  } catch {
    // Ignore storage access errors.
  }
}
