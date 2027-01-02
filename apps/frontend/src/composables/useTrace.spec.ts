import { describe, expect, it } from 'vitest';
import { useTrace } from './useTrace';

describe('useTrace', () => {
  it('should initialize correlationId and update it with W3C headers on createHeaders', () => {
    const { correlationId, createHeaders } = useTrace();
    const initialId = correlationId.value;
    expect(initialId.length).toBeGreaterThan(0);

    const headers = createHeaders();

    expect(headers['traceparent']).toMatch(/^00-[0-9a-f]{32}-[0-9a-f]{16}-01$/);
    expect(headers['x-correlation-id']).toBe(correlationId.value);
    expect(correlationId.value).not.toBe(initialId);
  });
});
