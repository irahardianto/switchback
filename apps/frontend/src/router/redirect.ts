const FALLBACK_ORIGIN = 'https://switchback.invalid';

function hasAsciiControlChar(value: string): boolean {
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f) {
      return true;
    }
  }
  return false;
}

function getBaseOrigin(): string {
  if (
    typeof window !== 'undefined' &&
    typeof window.location.origin === 'string' &&
    window.location.origin !== 'null'
  ) {
    return window.location.origin;
  }
  return FALLBACK_ORIGIN;
}

function isSafeRelativePrefix(raw: string): boolean {
  if (!raw.startsWith('/')) {
    return false;
  }
  if (raw.startsWith('//') || raw.startsWith('/\\')) {
    return false;
  }
  return !hasAsciiControlChar(raw);
}

function resolvesToSameOrigin(raw: string): boolean {
  const origin = getBaseOrigin();
  try {
    return new URL(raw, origin).origin === origin;
  } catch {
    return false;
  }
}

/**
 * Sanitizes a post-login redirect target to a safe same-origin relative path.
 *
 * Requires a leading `/`, rejects protocol-relative (`//`), backslash (`/\\`),
 * and ASCII control-character prefixes/payloads, and verifies same-origin URL
 * resolution against `window.location.origin`. Falls back to `'/'`.
 */
export function sanitizeRedirectPath(raw: unknown): string {
  if (typeof raw !== 'string' || raw.length === 0) {
    return '/';
  }
  if (!isSafeRelativePrefix(raw) || !resolvesToSameOrigin(raw)) {
    return '/';
  }
  return raw;
}
