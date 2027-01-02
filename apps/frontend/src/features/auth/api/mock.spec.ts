import { describe, expect, it } from 'vitest';
import { ApiProblemError } from '@/lib/apiClient';
import { createMockAuthApi } from './mock';

describe('createMockAuthApi', () => {
  it('should verify configured keys and reject unconfigured keys with 404', async () => {
    const api = createMockAuthApi();

    const garmin = await api.verifyApiKey('garmin_personal_api');
    expect(garmin.valid).toBe(true);
    expect(garmin.mode).toBe('mock');

    await expect(api.verifyApiKey('gemini')).rejects.toBeInstanceOf(ApiProblemError);

    const saved = await api.upsertApiKey('garmin_personal_api', {
      api_key: 'tok-updated-secret-9988',
      label: 'Updated Garmin',
      region: 'china',
    });
    expect(saved.masked_suffix).toBe('9988');
    expect(saved.region).toBe('china');

    const keys = await api.listApiKeys();
    expect(keys.keys.find((k) => k.provider === 'garmin_personal_api')?.masked_suffix).toBe('9988');
  });

  it('should merge defined profile, settings, and toggle updates and return Google token', async () => {
    const api = createMockAuthApi();
    await expect(api.signInWithGoogle()).resolves.toBe('mock-firebase-token');
    await expect(api.signOutExternal()).resolves.toBeUndefined();

    const profile = await api.updateProfile({ display_name: 'Alpine Athlete', units: 'imperial' });
    expect(profile.display_name).toBe('Alpine Athlete');
    expect(profile.units).toBe('imperial');

    const settings = await api.updateSettings({ garmin_region: 'china', theme_preference: 'dark' });
    expect(settings.garmin_region).toBe('china');

    const current = await api.getToggles();
    const updated = await api.updateToggles({
      sports: { ...current.sports, cycling: false },
      metrics: { ...current.metrics, hydration: true },
    });
    expect(updated.sports.cycling).toBe(false);
    expect(updated.metrics.hydration).toBe(true);
  });
});
