<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import {
  Activity,
  BookOpen,
  CalendarRange,
  Compass,
  GitPullRequest,
  HeartPulse,
  LayoutDashboard,
  LogOut,
  MessageSquare,
  Settings,
  X,
} from 'lucide-vue-next';
import SwitchbackLogo from './SwitchbackLogo.vue';

interface Props {
  mobileOpen?: boolean | undefined;
  userName?: string | undefined;
  userEmail?: string | undefined;
  pendingProposalsCount?: number | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  mobileOpen: false,
  userName: 'Athlete',
  userEmail: '',
  pendingProposalsCount: 0,
});

const emit = defineEmits<{
  'update:mobileOpen': [open: boolean];
  signOut: [];
}>();

const route = useRoute();
const isMobileViewport = ref(false);

interface NavItem {
  readonly label: string;
  readonly to: string;
  readonly icon: typeof LayoutDashboard;
  readonly matchPrefix?: string | undefined;
  readonly badge?: number | undefined;
}

const primaryItems = computed<readonly NavItem[]>(() => [
  { label: 'Today', to: '/', icon: LayoutDashboard },
  { label: 'Readiness', to: '/readiness', icon: HeartPulse },
  { label: 'Plans', to: '/plans', icon: CalendarRange },
  {
    label: 'Proposals',
    to: '/proposals',
    icon: GitPullRequest,
    badge: props.pendingProposalsCount > 0 ? props.pendingProposalsCount : undefined,
  },
  { label: 'Activities', to: '/activities', icon: Activity, matchPrefix: '/activities' },
  { label: 'AI Coach', to: '/coach', icon: MessageSquare },
]);

const initials = computed(() => {
  const parts = props.userName.trim().split(/\s+/);
  const first = parts[0]?.[0] ?? 'A';
  const second = parts[1]?.[0] ?? '';
  return `${first}${second}`.toUpperCase();
});

function isActivePath(to: string, matchPrefix?: string): boolean {
  if (to === '/') {
    return route.path === '/';
  }
  const prefix = matchPrefix ?? to;
  return route.path === prefix || route.path.startsWith(`${prefix}/`);
}

function isActive(item: NavItem): boolean {
  return isActivePath(item.to, item.matchPrefix);
}

function navAriaLabel(item: NavItem): string {
  return item.badge !== undefined ? `${item.label}, ${item.badge} pending` : item.label;
}

function closeMobile(): void {
  emit('update:mobileOpen', false);
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && props.mobileOpen) {
    event.preventDefault();
    event.stopPropagation();
    closeMobile();
  }
}

let mediaQuery: MediaQueryList | null = null;
function syncViewport(): void {
  isMobileViewport.value = mediaQuery?.matches ?? false;
}

watch(
  () => props.mobileOpen,
  (open) => {
    if (typeof document === 'undefined') return;
    if (open) {
      document.addEventListener('keydown', onKeydown);
    } else {
      document.removeEventListener('keydown', onKeydown);
    }
  },
  { immediate: true },
);

onMounted(() => {
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    mediaQuery = window.matchMedia('(max-width: 767px)');
    syncViewport();
    mediaQuery.addEventListener('change', syncViewport);
  }
});

onUnmounted(() => {
  if (typeof document !== 'undefined') {
    document.removeEventListener('keydown', onKeydown);
  }
  mediaQuery?.removeEventListener('change', syncViewport);
});
</script>

<template>
  <div v-if="mobileOpen" class="sb-sidenav-backdrop" aria-hidden="true" @click="closeMobile" />

  <aside
    id="switchback-side-nav"
    :class="['sb-sidenav', { 'sb-sidenav--mobile-open': mobileOpen }]"
    :inert="isMobileViewport && !mobileOpen"
    aria-label="Primary"
  >
    <div class="sb-sidenav__brand">
      <RouterLink to="/" class="sb-sidenav__brand-link" @click="closeMobile">
        <SwitchbackLogo :size="28" show-wordmark />
      </RouterLink>
      <button
        type="button"
        class="sb-sidenav__close"
        aria-label="Close navigation menu"
        @click="closeMobile"
      >
        <X :size="18" aria-hidden="true" />
      </button>
    </div>

    <nav class="sb-sidenav__nav" aria-label="Main navigation">
      <RouterLink
        v-for="item in primaryItems"
        :key="item.to"
        :to="item.to"
        :title="item.label"
        :aria-label="navAriaLabel(item)"
        :aria-current="isActive(item) ? 'page' : undefined"
        :class="['sb-nav-link', { 'sb-nav-link--active': isActive(item) }]"
        @click="closeMobile"
      >
        <component :is="item.icon" :size="18" class="sb-nav-link__icon" aria-hidden="true" />
        <span class="sb-nav-link__label">{{ item.label }}</span>
        <span v-if="item.badge !== undefined" class="font-telemetry sb-nav-link__badge">
          {{ item.badge }}
        </span>
      </RouterLink>

      <div class="sb-sidenav__divider" role="separator" />

      <RouterLink
        to="/glossary"
        title="Glossary"
        aria-label="Glossary"
        :aria-current="isActivePath('/glossary') ? 'page' : undefined"
        :class="['sb-nav-link', { 'sb-nav-link--active': isActivePath('/glossary') }]"
        @click="closeMobile"
      >
        <BookOpen :size="18" class="sb-nav-link__icon" aria-hidden="true" />
        <span class="sb-nav-link__label">Glossary</span>
      </RouterLink>

      <RouterLink
        to="/settings"
        title="Settings"
        aria-label="Settings"
        :aria-current="isActivePath('/settings') ? 'page' : undefined"
        :class="['sb-nav-link', { 'sb-nav-link--active': isActivePath('/settings') }]"
        @click="closeMobile"
      >
        <Settings :size="18" class="sb-nav-link__icon" aria-hidden="true" />
        <span class="sb-nav-link__label">Settings</span>
      </RouterLink>
    </nav>

    <div class="sb-sidenav__footer">
      <div class="sb-user-chip">
        <span class="sb-user-chip__avatar" aria-hidden="true">{{ initials }}</span>
        <div class="sb-user-chip__meta">
          <span class="sb-user-chip__name">{{ userName }}</span>
          <span v-if="userEmail" class="sb-user-chip__email">{{ userEmail }}</span>
        </div>
        <button
          type="button"
          class="sb-user-chip__signout"
          title="Sign out"
          aria-label="Sign out"
          @click="emit('signOut')"
        >
          <LogOut :size="16" aria-hidden="true" />
        </button>
      </div>
      <div class="sb-sidenav__foot-note">
        <Compass :size="12" aria-hidden="true" />
        <span>Garmin Personal API</span>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.sb-sidenav-backdrop {
  position: fixed;
  inset: 0;
  z-index: var(--z-drawer-backdrop);
  background-color: var(--bg-backdrop);
}

.sb-sidenav {
  position: fixed;
  top: 0;
  bottom: 0;
  left: 0;
  z-index: var(--z-drawer);
  display: flex;
  flex-direction: column;
  width: min(300px, 85vw);
  background-color: var(--bg-surface);
  border-right: 1px solid var(--border-hairline);
  transform: translateX(-100%);
  transition: transform var(--duration-moderate) var(--ease-out-expo);
  padding-top: var(--safe-top);
  padding-bottom: var(--safe-bottom);
}

.sb-sidenav--mobile-open {
  transform: translateX(0);
  box-shadow: var(--shadow-lg);
}

.sb-sidenav__brand {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: var(--topbar-height);
  padding: 0 var(--space-4);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-sidenav__brand-link {
  text-decoration: none;
  display: inline-flex;
  align-items: center;
}

.sb-sidenav__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: var(--space-11);
  height: var(--space-11);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
}

.sb-sidenav__nav {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  padding: var(--space-4) var(--space-3);
  overflow-y: auto;
}

.sb-nav-link {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--space-3);
  min-height: 40px;
  padding: 0 var(--space-3);
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 500;
  text-decoration: none;
  transition: var(--transition-colors);
}

.sb-nav-link:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-nav-link--active {
  background-color: var(--brand-soft);
  color: var(--brand-text);
  font-weight: 600;
}

.sb-nav-link--active::before {
  content: '';
  position: absolute;
  left: 0;
  top: 8px;
  bottom: 8px;
  width: 2.5px;
  border-radius: var(--radius-pill);
  background-color: var(--brand-primary);
}

.sb-nav-link__icon {
  flex-shrink: 0;
}

.sb-nav-link__label {
  flex: 1;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-nav-link__badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  height: 20px;
  padding: 0 6px;
  border-radius: var(--radius-pill);
  background-color: var(--signal-caution-soft);
  color: var(--signal-caution-text);
  font-size: 0.6875rem;
  font-weight: 600;
}

.sb-sidenav__divider {
  height: 1px;
  margin: var(--space-2) var(--space-2);
  background-color: var(--border-hairline);
}

.sb-sidenav__footer {
  padding: var(--space-3);
  border-top: 1px solid var(--border-hairline);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-user-chip {
  display: flex;
  align-items: center;
  gap: var(--space-2-5);
  padding: var(--space-2);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
}

.sb-user-chip__avatar {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: var(--radius-pill);
  background-color: var(--brand-soft);
  color: var(--brand-text);
  font-family: var(--font-display);
  font-size: var(--text-caption);
  font-weight: 700;
  flex-shrink: 0;
}

.sb-user-chip__meta {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.sb-user-chip__name {
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-user-chip__email {
  font-size: 0.6875rem;
  color: var(--text-muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-user-chip__signout {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border: 0;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  flex-shrink: 0;
}

.sb-user-chip__signout:hover {
  background-color: var(--bg-hover);
  color: var(--signal-rest);
}

@media (pointer: coarse), (max-width: 767px) {
  .sb-nav-link {
    min-height: var(--space-11);
  }

  .sb-user-chip__signout {
    min-width: var(--space-11);
    min-height: var(--space-11);
  }
}

.sb-sidenav__foot-note {
  display: flex;
  align-items: center;
  gap: var(--space-1-5);
  padding: 0 var(--space-2);
  font-size: 0.6875rem;
  color: var(--text-muted);
}

/* Tablet collapsed icon rail */
@media (min-width: 768px) {
  .sb-sidenav-backdrop,
  .sb-sidenav__close {
    display: none;
  }

  .sb-sidenav {
    position: sticky;
    top: 0;
    height: 100svh;
    height: 100dvh;
    width: var(--sidebar-collapsed-width);
    transform: none;
    z-index: var(--z-fixed);
    flex-shrink: 0;
  }

  .sb-sidenav__brand {
    justify-content: center;
    padding: 0;
  }

  .sb-sidenav__brand :deep(.sb-logo__wordmark),
  .sb-nav-link__label,
  .sb-nav-link__badge,
  .sb-user-chip__meta,
  .sb-sidenav__foot-note {
    display: none;
  }

  .sb-nav-link {
    justify-content: center;
    padding: 0;
  }

  .sb-user-chip {
    flex-direction: column;
    gap: var(--space-1-5);
    padding: var(--space-1-5);
  }
}

/* Desktop full sidebar */
@media (min-width: 1024px) {
  .sb-sidenav {
    width: var(--sidebar-width);
  }

  .sb-sidenav__brand {
    justify-content: flex-start;
    padding: 0 var(--space-4);
  }

  .sb-sidenav__brand :deep(.sb-logo__wordmark),
  .sb-nav-link__label,
  .sb-nav-link__badge,
  .sb-user-chip__meta,
  .sb-sidenav__foot-note {
    display: flex;
  }

  .sb-nav-link__label {
    display: inline;
  }

  .sb-nav-link {
    justify-content: flex-start;
    padding: 0 var(--space-3);
  }

  .sb-user-chip {
    flex-direction: row;
    gap: var(--space-2-5);
    padding: var(--space-2);
  }
}
</style>
