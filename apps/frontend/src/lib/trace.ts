/** Generates cryptographically random lowercase hex of the given byte length. */
function randomHex(byteLength: number): string {
  const bytes = new Uint8Array(byteLength);
  crypto.getRandomValues(bytes);
  let out = '';
  for (const byte of bytes) {
    out += byte.toString(16).padStart(2, '0');
  }
  return out;
}

/** Ensures a random ID byte sequence is not all zeroes per W3C Trace Context rules. */
function nonZeroHex(byteLength: number): string {
  const hex = randomHex(byteLength);
  if (/^0+$/.test(hex)) {
    return `${'0'.repeat(hex.length - 1)}1`;
  }
  return hex;
}

/**
 * Generates a W3C Trace Context `traceparent` header value (`00-<32-hex>-<16-hex>-01`).
 *
 * @returns Valid sampled W3C traceparent header string.
 */
export function generateTraceparent(): string {
  const traceId = nonZeroHex(16);
  const spanId = nonZeroHex(8);
  return `00-${traceId}-${spanId}-01`;
}

/**
 * Generates a UUID v4 correlation ID for request tracing across frontend and backend logs.
 *
 * @returns RFC 4122 UUID v4 string.
 */
export function generateCorrelationId(): string {
  if (typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  const hex = randomHex(16);
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-4${hex.slice(13, 16)}-a${hex.slice(17, 20)}-${hex.slice(20, 32)}`;
}
