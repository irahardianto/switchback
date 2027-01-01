import { ref } from 'vue';
import { generateCorrelationId, generateTraceparent } from '@/lib/trace';

/** Composable exposing W3C Trace Context header helpers and latest correlation ID. */
export function useTrace() {
  const correlationId = ref<string>(generateCorrelationId());

  function createHeaders(): Record<string, string> {
    const id = generateCorrelationId();
    correlationId.value = id;
    return {
      traceparent: generateTraceparent(),
      'x-correlation-id': id,
    };
  }

  return {
    correlationId,
    createHeaders,
  };
}
