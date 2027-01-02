import { describe, expect, it, vi } from 'vitest';
import {
  clearStaleChunkGuard,
  isStaleChunkError,
  recoverFromStaleChunkError,
} from './chunkRecovery';
import type { ChunkRecoveryAdapter } from './chunkRecovery';

describe('chunkRecovery', () => {
  it('detects dynamic import and MIME stale chunk failures', () => {
    expect(
      isStaleChunkError(
        new TypeError(
          'Failed to fetch dynamically imported module: https://switchback-prod-519510.web.app/assets/SettingsView-M5tf6ed3.js',
        ),
      ),
    ).toBe(true);
    expect(isStaleChunkError('Importing a module script failed.')).toBe(true);
    expect(isStaleChunkError(new Error('Expected a JavaScript-or-Wasm module script'))).toBe(true);
    expect(isStaleChunkError(new Error('Network offline'))).toBe(false);
  });

  it('triggers a single guarded navigation and prevents reload loops', () => {
    const store = new Map<string, string>();
    const navigate = vi.fn();
    const adapter: ChunkRecoveryAdapter = {
      getStorageItem: (k) => store.get(k) ?? null,
      setStorageItem: (k, v) => {
        store.set(k, v);
      },
      navigate,
    };
    const err = new TypeError('Failed to fetch dynamically imported module: /assets/Settings.js');

    expect(recoverFromStaleChunkError(err, '/settings', adapter)).toBe(true);
    expect(navigate).toHaveBeenCalledTimes(1);
    expect(navigate).toHaveBeenCalledWith('/settings');

    // Second failure on the same route must NOT loop
    expect(recoverFromStaleChunkError(err, '/settings', adapter)).toBe(false);
    expect(navigate).toHaveBeenCalledTimes(1);

    // Clearing the guard after successful load allows future post-deploy recoveries
    clearStaleChunkGuard('/settings', (k) => store.delete(k));
    expect(recoverFromStaleChunkError(err, '/settings', adapter)).toBe(true);
    expect(navigate).toHaveBeenCalledTimes(2);
  });

  it('sanitizes protocol-relative, backslash, or external paths to root and normalizes hash guard keys', () => {
    const store = new Map<string, string>();
    const navigate = vi.fn();
    const adapter: ChunkRecoveryAdapter = {
      getStorageItem: (k) => store.get(k) ?? null,
      setStorageItem: (k, v) => {
        store.set(k, v);
      },
      navigate,
    };
    const err = new TypeError('Failed to fetch dynamically imported module: /assets/Settings.js');

    expect(recoverFromStaleChunkError(err, '//evil.example/phish', adapter)).toBe(true);
    expect(navigate).toHaveBeenCalledWith('/');

    clearStaleChunkGuard('/', (k) => store.delete(k));
    expect(recoverFromStaleChunkError(err, '/\\evil.example/phish', adapter)).toBe(true);
    expect(navigate).toHaveBeenLastCalledWith('/');

    // Guard key ignores hash fragment while navigation target preserves it
    expect(recoverFromStaleChunkError(err, '/glossary#atl', adapter)).toBe(true);
    expect(navigate).toHaveBeenLastCalledWith('/glossary#atl');
    expect(recoverFromStaleChunkError(err, '/glossary#ctl', adapter)).toBe(false);
    clearStaleChunkGuard('/glossary', (k) => store.delete(k));
    expect(recoverFromStaleChunkError(err, '/glossary#ctl', adapter)).toBe(true);
    expect(navigate).toHaveBeenLastCalledWith('/glossary#ctl');
  });

  it('uses the default browser sessionStorage adapter and swallows storage errors', () => {
    const assignSpy = vi.fn();
    Object.defineProperty(window, 'location', {
      configurable: true,
      writable: true,
      value: { assign: assignSpy },
    });
    window.sessionStorage.clear();

    const err = new Error('Loading chunk 42 failed');
    expect(recoverFromStaleChunkError(err, '/plans')).toBe(true);
    expect(assignSpy).toHaveBeenCalledWith('/plans');
    expect(recoverFromStaleChunkError(err, '/plans')).toBe(false);

    clearStaleChunkGuard('/plans');
    expect(window.sessionStorage.getItem('switchback-chunk-reload:/plans')).toBeNull();

    // Non-error values return false immediately
    expect(isStaleChunkError(42)).toBe(false);

    // Storage access errors fail closed without throwing
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked');
    });
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('blocked');
    });
    vi.spyOn(Storage.prototype, 'removeItem').mockImplementation(() => {
      throw new Error('blocked');
    });

    expect(recoverFromStaleChunkError(err, '/coach')).toBe(true);
    expect(() => {
      clearStaleChunkGuard('/coach');
    }).not.toThrow();
  });
});
