import { beforeEach, describe, expect, it } from 'vitest';
import { mount } from '@vue/test-utils';
import { useTheme } from '@/composables/useTheme';
import type { UserSettings, UserToggles } from '../types';
import AppearanceCard from './AppearanceCard.vue';
import SyncCadenceCard from './SyncCadenceCard.vue';
import VisibilityTogglesCard from './VisibilityTogglesCard.vue';

const baseSettings: UserSettings = {
  morning_sync_time: '04:00',
  evening_sync_time: '20:00',
  auto_sync_enabled: true,
  garmin_region: 'global',
  llm_provider_preference: 'auto',
  llm_model: null,
  theme_preference: 'light',
  coach_persona: 'pragmatic_alpine',
  recovery_sensitivity: 'balanced',
  updated_at: '2026-12-31T08:00:00Z',
};

const baseToggles: UserToggles = {
  sports: {
    running: true,
    cycling: true,
    swimming: true,
    triathlon: true,
    strength: true,
    other: true,
  },
  metrics: {
    sleep: true,
    hrv: true,
    resting_hr: true,
    body_battery: true,
    stress: true,
    spo2: true,
    vo2_max: true,
    hr_zones: true,
    weight: true,
    strength_load: true,
    steps: false,
    hydration: false,
  },
  updated_at: '2026-12-31T08:00:00Z',
};

describe('Settings feature cards', () => {
  beforeEach(() => {
    window.localStorage.clear();
    useTheme().setTheme('light');
  });

  it('AppearanceCard switches theme via useTheme and emits saveSettings', async () => {
    const wrapper = mount(AppearanceCard, {
      props: {
        settings: baseSettings,
        units: 'metric',
      },
    });

    const darkBtn = wrapper.findAll('[role="radio"]').find((b) => b.text().includes('Dark'));
    await darkBtn?.trigger('click');

    expect(useTheme().themeMode.value).toBe('dark');
    expect(document.documentElement.classList.contains('dark')).toBe(true);
    expect(wrapper.emitted('saveSettings')?.[0]).toEqual([{ theme_preference: 'dark' }]);
  });

  it('SyncCadenceCard validates HH:MM inputs and emits updated schedule and timezone', async () => {
    const wrapper = mount(SyncCadenceCard, {
      props: {
        settings: baseSettings,
        timezone: 'America/Denver',
      },
    });

    const timeInputs = wrapper.findAll('input[type="time"]');
    await timeInputs[0]?.setValue('05:30');
    await timeInputs[1]?.setValue('21:15');

    const selects = wrapper.findAll('select');
    await selects[0]?.setValue('Europe/Zurich');
    await selects[1]?.setValue('china');

    await wrapper.find('#sync-cadence-form').trigger('submit');

    expect(wrapper.emitted('saveProfile')?.[0]).toEqual([{ timezone: 'Europe/Zurich' }]);
    expect(wrapper.emitted('saveSettings')?.[0]).toEqual([
      {
        auto_sync_enabled: true,
        morning_sync_time: '05:30',
        evening_sync_time: '21:15',
        garmin_region: 'china',
      },
    ]);
  });

  it('VisibilityTogglesCard toggles curated sports/metrics and emits full replacement payload', async () => {
    const wrapper = mount(VisibilityTogglesCard, {
      props: {
        toggles: baseToggles,
      },
    });

    const switches = wrapper.findAll('button[role="switch"]');
    // Toggle the last metric ('Hydration') from false -> true
    const hydrationSwitch = switches[switches.length - 1];
    await hydrationSwitch?.trigger('click');

    const saveBtn = wrapper.findAll('button').find((b) => b.text().includes('Save Visibility'));
    await saveBtn?.trigger('click');

    const emitted = wrapper.emitted('save');
    expect(emitted).toHaveLength(1);
    const payload = emitted?.[0]?.[0] as { metrics: { hydration: boolean } };
    expect(payload.metrics.hydration).toBe(true);
  });
});
