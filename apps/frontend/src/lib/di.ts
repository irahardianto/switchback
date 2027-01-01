import type { InjectionKey } from 'vue';
import type { ApiClient } from './apiClient';

/** Vue dependency injection key for the shared HTTP/SSE `ApiClient`. */
export const API_CLIENT_KEY: InjectionKey<ApiClient> = Symbol('switchback:api-client');
