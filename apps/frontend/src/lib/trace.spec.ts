import { describe, expect, it } from 'vitest';
import { generateCorrelationId, generateTraceparent } from './trace';

describe('trace', () => {
  it('generates a valid sampled W3C traceparent header', () => {
    const traceparent = generateTraceparent();
    expect(traceparent).toMatch(/^00-[0-9a-f]{32}-[0-9a-f]{16}-01$/);

    const parts = traceparent.split('-');
    expect(parts[1]).not.toBe('0'.repeat(32));
    expect(parts[2]).not.toBe('0'.repeat(16));
  });

  it('generates unique traceparent values across calls', () => {
    const first = generateTraceparent();
    const second = generateTraceparent();
    expect(first).not.toBe(second);
  });

  it('generates a valid UUID v4 correlation ID', () => {
    const id = generateCorrelationId();
    expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i);
  });
});
