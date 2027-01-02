<script setup lang="ts">
import { computed, defineAsyncComponent, onMounted, onUnmounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useAuth } from '@/composables/useAuth';
import { ToastContainer } from '@/components/ui';
import { closeAllTermPopovers } from '@/features/glossary/popoverState';
import CoachDrawer from './CoachDrawer.vue';
import MobileBottomNav from './MobileBottomNav.vue';
import SideNav from './SideNav.vue';
import TopBar from './TopBar.vue';

interface Props {
  title: string;
  pendingProposalsCount?: number | undefined;
  flush?: boolean | undefined;
}

withDefaults(defineProps<Props>(), {
  pendingProposalsCount: 0,
  flush: false,
});

// Async import prevents a static cycle because CoachPanel/CoachMessageBubble import SwitchbackLogo.
const CoachPanel = defineAsyncComponent(() => import('@/features/coach/components/CoachPanel.vue'));

const route = useRoute();
const router = useRouter();
const { user, signOut } = useAuth();

const mobileMenuOpen = ref(false);
const coachOpen = ref(false);

const isCoachRoute = computed(() => route.path === '/coach' || route.path.startsWith('/coach/'));
const shouldAutofocusDrawer = computed(() =>
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia('(pointer: fine)').matches
    : true,
);

function toggleCoach(): void {
  if (isCoachRoute.value) {
    coachOpen.value = false;
    document.querySelector<HTMLTextAreaElement>('main textarea')?.focus({ preventScroll: true });
    return;
  }
  const nextOpen = !coachOpen.value;
  if (nextOpen) {
    closeAllTermPopovers();
  }
  coachOpen.value = nextOpen;
}

watch(isCoachRoute, (onCoach) => {
  if (onCoach) {
    coachOpen.value = false;
  }
});

async function handleSignOut(): Promise<void> {
  await signOut();
  await router.push('/login');
}

function onGlobalKeydown(event: KeyboardEvent): void {
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
    event.preventDefault();
    toggleCoach();
  }
}

onMounted(() => {
  document.addEventListener('keydown', onGlobalKeydown);
});

onUnmounted(() => {
  document.removeEventListener('keydown', onGlobalKeydown);
});
</script>

<template>
  <div :class="['sb-shell', { 'sb-shell--flush': flush }]">
    <a href="#main-content" class="skip-link">Skip to main content</a>

    <SideNav
      v-model:mobile-open="mobileMenuOpen"
      :user-name="user?.display_name ?? 'Athlete'"
      :user-email="user?.email ?? ''"
      :pending-proposals-count="pendingProposalsCount"
      @sign-out="handleSignOut"
    />

    <div class="sb-shell__workspace">
      <TopBar
        :title="title"
        :coach-open="coachOpen"
        :menu-open="mobileMenuOpen"
        @open-menu="mobileMenuOpen = true"
        @toggle-coach="toggleCoach"
      >
        <template v-if="$slots.sync" #sync>
          <slot name="sync" />
        </template>
      </TopBar>

      <main
        id="main-content"
        tabindex="-1"
        :class="['sb-shell__main', { 'sb-shell__main--flush': flush }]"
      >
        <div :class="['sb-shell__content', { 'sb-shell__content--flush': flush }]">
          <slot />
        </div>
      </main>
    </div>

    <CoachDrawer v-model="coachOpen" flush>
      <slot name="coach">
        <CoachPanel
          v-if="!isCoachRoute"
          compact
          :autofocus="shouldAutofocusDrawer"
          @close="coachOpen = false"
        />
      </slot>
    </CoachDrawer>

    <MobileBottomNav />
    <ToastContainer />
  </div>
</template>

<style scoped>
.sb-shell {
  display: flex;
  min-height: 100svh;
  background-color: var(--bg-canvas);
}

.sb-shell--flush {
  height: 100svh;
  height: 100dvh;
  overflow: hidden;
}

.sb-shell__workspace {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.sb-shell--flush .sb-shell__workspace {
  overflow: hidden;
}

.sb-shell__main {
  flex: 1;
  min-width: 0;
  padding: var(--space-5) var(--page-pad-x-mobile)
    calc(var(--bottom-nav-height) + var(--safe-bottom) + var(--space-6));
  outline: none;
}

.sb-shell__main--flush {
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  padding: 0 0 calc(var(--bottom-nav-height) + var(--safe-bottom)) 0;
}

.sb-shell__content {
  width: 100%;
  max-width: var(--content-max-width);
  margin: 0 auto;
}

.sb-shell__content--flush {
  flex: 1;
  min-height: 0;
  max-width: none;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

@media (min-width: 768px) {
  .sb-shell__main {
    padding: var(--space-6) var(--page-pad-x-tablet) var(--space-8);
  }

  .sb-shell__main--flush {
    padding: 0;
  }
}

@media (min-width: 1024px) {
  .sb-shell__main {
    padding: var(--space-7) var(--page-pad-x-desktop) var(--space-10);
  }

  .sb-shell__main--flush {
    padding: 0;
  }
}
</style>
