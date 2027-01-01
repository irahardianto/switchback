<script setup lang="ts">
import { computed, onMounted } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { AlertCircle, LogIn, Monitor, Moon, RefreshCw, Sun } from 'lucide-vue-next';
import { useAuth } from '@/composables/useAuth';
import { useTheme } from '@/composables/useTheme';
import { BaseButton, ToastContainer } from '@/components/ui';
import { SwitchbackLogo } from '@/components/layout';
import { sanitizeRedirectPath } from '@/router/redirect';

const route = useRoute();
const router = useRouter();
const {
  authConfig,
  initialized,
  loading,
  error,
  devLoginAvailable,
  firebaseAuthAvailable,
  bootstrap,
  signInDev,
  signInWithGoogle,
} = useAuth();
const { themeMode, cycleTheme } = useTheme();

const themeAriaLabel = computed(() => {
  if (themeMode.value === 'dark') return 'Theme: Dark (switch to System)';
  if (themeMode.value === 'system') return 'Theme: System (switch to Light)';
  return 'Theme: Light (switch to Dark)';
});

const safeRedirectTarget = computed(() => sanitizeRedirectPath(route.query['redirect']));

async function handleGoogleSignIn(): Promise<void> {
  try {
    await signInWithGoogle();
    await router.push(safeRedirectTarget.value);
  } catch {
    // Error is already surfaced via auth store reactive state.
  }
}

async function handleDevSignIn(): Promise<void> {
  try {
    await signInDev();
    await router.push(safeRedirectTarget.value);
  } catch {
    // Error is already surfaced via auth store reactive state.
  }
}

async function handleRetryBootstrap(): Promise<void> {
  await bootstrap();
}

onMounted(async () => {
  if (!initialized.value) {
    await bootstrap();
  }
});
</script>

<template>
  <div class="sb-login">
    <svg
      class="sb-login__contours contour-layer"
      viewBox="0 0 1440 900"
      preserveAspectRatio="xMidYMid slice"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <!-- Top-left survey rings -->
      <path
        d="M-80 280C40 240 160 210 240 110C300 35 310 -30 340 -80"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-backdrop)"
        stroke-width="1"
      />
      <path
        d="M-90 360C70 310 210 265 315 140C390 50 400 -25 445 -90"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-backdrop)"
        stroke-width="1"
      />
      <path
        d="M-100 445C105 385 275 320 395 170C480 65 505 -20 560 -95"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-backdrop)"
        stroke-width="1"
        stroke-dasharray="2 12"
      />
      <path
        d="M-110 535C145 460 335 380 480 205C580 85 615 -10 680 -100"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-backdrop)"
        stroke-width="1"
      />
      <!-- Bottom-right survey rings -->
      <path
        d="M1520 590C1385 620 1260 660 1175 760C1110 835 1100 905 1070 960"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-backdrop)"
        stroke-width="1"
      />
      <path
        d="M1530 505C1355 545 1205 600 1095 725C1015 815 995 895 955 965"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-backdrop)"
        stroke-width="1"
      />
      <path
        d="M1540 415C1320 465 1145 535 1010 685C920 785 885 880 835 970"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-backdrop)"
        stroke-width="1"
        stroke-dasharray="2 12"
      />
      <path
        d="M1550 325C1285 390 1085 470 925 650C820 770 770 875 710 975"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-backdrop)"
        stroke-width="1"
      />
    </svg>

    <button
      type="button"
      class="sb-login__theme-btn"
      :aria-label="themeAriaLabel"
      :title="themeAriaLabel"
      @click="cycleTheme"
    >
      <Sun v-if="themeMode === 'light'" :size="18" aria-hidden="true" />
      <Moon v-else-if="themeMode === 'dark'" :size="18" aria-hidden="true" />
      <Monitor v-else :size="18" aria-hidden="true" />
    </button>

    <main id="main-content" class="sb-login__main">
      <div class="sb-login__card">
        <div class="sb-login__brand">
          <SwitchbackLogo :size="40" show-wordmark />
          <p class="sb-login__tagline">Rise through every turn.</p>
        </div>

        <h1 class="sb-login__headline">
          Adaptive endurance training, calibrated to your recovery.
        </h1>

        <p class="sb-login__desc">
          Sign in to review daily readiness, unified training plans, and adaptive schedule
          proposals. Access is restricted to allowlisted athletes.
        </p>

        <div v-if="error" class="sb-login__error" role="alert">
          <AlertCircle :size="16" class="sb-login__error-icon" aria-hidden="true" />
          <div class="sb-login__error-body">
            <p class="sb-login__error-text">{{ error }}</p>
            <button
              v-if="!authConfig"
              type="button"
              class="sb-login__retry"
              @click="handleRetryBootstrap"
            >
              <RefreshCw :size="12" aria-hidden="true" />
              Retry connection
            </button>
          </div>
        </div>

        <div class="sb-login__actions">
          <BaseButton
            v-if="firebaseAuthAvailable"
            variant="primary"
            size="lg"
            full-width
            :loading="loading"
            @click="handleGoogleSignIn"
          >
            <template #leading>
              <LogIn :size="18" aria-hidden="true" />
            </template>
            {{ loading ? 'Signing in…' : 'Continue with Google' }}
          </BaseButton>

          <BaseButton
            v-if="devLoginAvailable"
            :variant="firebaseAuthAvailable ? 'secondary' : 'primary'"
            size="lg"
            full-width
            :loading="loading"
            @click="handleDevSignIn"
          >
            <template #leading>
              <LogIn :size="18" aria-hidden="true" />
            </template>
            {{ loading ? 'Signing in…' : 'Dev Sign-In (Local Athlete)' }}
          </BaseButton>

          <BaseButton
            v-if="!firebaseAuthAvailable && !devLoginAvailable && !loading"
            variant="secondary"
            size="lg"
            full-width
            @click="handleRetryBootstrap"
          >
            <template #leading>
              <RefreshCw :size="16" aria-hidden="true" />
            </template>
            Reconnect to Server
          </BaseButton>
        </div>

        <p class="sb-login__footer">
          Personal invite-only access · Garmin Connect Personal API · AGPL-3.0
        </p>
      </div>
    </main>

    <ToastContainer />
  </div>
</template>

<style scoped>
.sb-login {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 100svh;
  padding: var(--space-5) var(--space-4);
  background-color: var(--bg-canvas);
  overflow: hidden;
}

.sb-login__contours {
  position: fixed;
  inset: -16px;
  width: calc(100% + 32px);
  height: calc(100% + 32px);
  pointer-events: none;
  z-index: var(--z-base);
}

.sb-login__theme-btn {
  position: fixed;
  top: calc(var(--safe-top) + var(--space-4));
  right: calc(var(--safe-right) + var(--space-4));
  z-index: var(--z-raised);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: var(--space-11);
  height: var(--space-11);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
  background-color: var(--bg-surface);
  color: var(--text-secondary);
  cursor: pointer;
  box-shadow: var(--shadow-xs);
  transition: var(--transition-colors);
}

.sb-login__theme-btn:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-login__main {
  position: relative;
  z-index: var(--z-raised);
  width: 100%;
  max-width: 420px;
}

.sb-login__card {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
  padding: 36px 32px;
  background-color: var(--bg-surface);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-xl);
  box-shadow: var(--shadow-md);
  animation: fade-rise var(--duration-slow) var(--ease-out-expo) both;
}

.sb-login__brand {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-login__tagline {
  margin: 0;
  font-family: var(--font-body);
  font-size: 0.875rem;
  color: var(--text-secondary);
}

.sb-login__headline {
  font-family: var(--font-display);
  font-size: 1.375rem;
  font-weight: 700;
  line-height: 1.25;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.sb-login__desc {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.55;
  color: var(--text-secondary);
}

.sb-login__error {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2-5);
  padding: var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
  border: 1px solid var(--signal-rest);
}

.sb-login__error-icon {
  flex-shrink: 0;
  margin-top: 2px;
}

.sb-login__error-body {
  display: flex;
  flex-direction: column;
  gap: var(--space-1-5);
}

.sb-login__error-text {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.45;
}

.sb-login__retry {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  width: fit-content;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--signal-rest-text);
  font-size: var(--text-caption);
  font-weight: 600;
  text-decoration: underline;
  cursor: pointer;
}

.sb-login__actions {
  display: flex;
  flex-direction: column;
  gap: var(--space-2-5);
}

.sb-login__footer {
  margin: 0;
  padding-top: var(--space-3);
  border-top: 1px solid var(--border-hairline);
  font-size: var(--text-caption);
  color: var(--text-muted);
  text-align: center;
}

@media (max-width: 420px) {
  .sb-login__card {
    padding: 28px 22px;
  }
}
</style>
