import { describe, expect, it } from 'vitest';
import { sanitizeRedirectPath } from './redirect';

describe('sanitizeRedirectPath', () => {
  it.each([
    '/',
    '/plans',
    '/readiness',
    '/activities/act-123',
    '/coach?context=plans&prompt=Build%20marathon%20plan#composer',
  ])('preserves valid same-origin internal path: %s', (path) => {
    expect(sanitizeRedirectPath(path)).toBe(path);
  });

  it.each([
    '/\\evil.com',
    '/\\evil.com/login',
    '//evil.com',
    '///evil.com',
    'https://evil.com/plans',
    'http://evil.com',
    'javascript:alert(1)',
    'data:text/html,<script>alert(1)</script>',
    'plans',
    '',
  ])('rejects open-redirect or non-relative path: %s', (unsafePath) => {
    expect(sanitizeRedirectPath(unsafePath)).toBe('/');
  });

  it.each([
    '/plans\x00/admin',
    '/plans\r\nSet-Cookie: a=b',
    '/plans\n/evil',
    '/\t//evil.com',
    '/plans\x1f',
    '/plans\x7f',
  ])('rejects paths containing ASCII control characters: %j', (controlPath) => {
    expect(sanitizeRedirectPath(controlPath)).toBe('/');
  });

  it.each([undefined, null, 123, { path: '/plans' }, ['/plans', '/settings']])(
    'falls back to "/" for non-string query input: %j',
    (input) => {
      expect(sanitizeRedirectPath(input)).toBe('/');
    },
  );
});
