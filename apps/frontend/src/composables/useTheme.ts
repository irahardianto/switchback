import { computed, ref } from 'vue';

/** Supported theme preference values persisted in `localStorage['switchback-theme']`. */
export type ThemeMode = 'light' | 'dark' | 'system';

const STORAGE_KEY = 'switchback-theme';

function readStoredTheme(): ThemeMode {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw === 'light' || raw === 'dark' || raw === 'system') {
      return raw;
    }
  } catch {
    // Storage may be blocked in private contexts; default to light-first brand palette.
  }
  return 'light';
}

function writeStoredTheme(mode: ThemeMode): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, mode);
  } catch {
    // Ignore quota/security storage errors.
  }
}

function getSystemDarkMatches(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-color-scheme: dark)').matches;
}

const themeMode = ref<ThemeMode>(typeof window !== 'undefined' ? readStoredTheme() : 'light');
const systemPrefersDark = ref<boolean>(
  typeof window !== 'undefined' ? getSystemDarkMatches() : false,
);
let mediaListenerAttached = false;

function applyThemeClass(mode: ThemeMode): void {
  if (typeof document === 'undefined') {
    return;
  }
  const root = document.documentElement;
  root.classList.remove('light', 'dark');
  if (mode === 'light' || mode === 'dark') {
    root.classList.add(mode);
  }
}

function ensureSystemListener(): void {
  if (
    mediaListenerAttached ||
    typeof window === 'undefined' ||
    typeof window.matchMedia !== 'function'
  ) {
    return;
  }
  const query = window.matchMedia('(prefers-color-scheme: dark)');
  query.addEventListener('change', (event) => {
    systemPrefersDark.value = event.matches;
  });
  mediaListenerAttached = true;
}

/**
 * Global light-first theme composable managing `light | dark | system` state,
 * `localStorage` persistence, and `<html>` `.light` / `.dark` classes.
 */
export function useTheme() {
  ensureSystemListener();
  applyThemeClass(themeMode.value);

  const isDark = computed<boolean>(() =>
    themeMode.value === 'system' ? systemPrefersDark.value : themeMode.value === 'dark',
  );

  function setTheme(mode: ThemeMode): void {
    themeMode.value = mode;
    writeStoredTheme(mode);
    applyThemeClass(mode);
  }

  function cycleTheme(): void {
    const order: readonly ThemeMode[] = ['light', 'dark', 'system'];
    const currentIdx = order.indexOf(themeMode.value);
    const next = order[(currentIdx + 1) % order.length] ?? 'light';
    setTheme(next);
  }

  function toggleTheme(): void {
    setTheme(isDark.value ? 'light' : 'dark');
  }

  return {
    themeMode,
    isDark,
    setTheme,
    cycleTheme,
    toggleTheme,
  };
}
