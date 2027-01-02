import { createRouter, createWebHistory } from 'vue-router';
import type { RouteRecordRaw } from 'vue-router';
import { useAuthStore } from '@/features/auth';
import { closeAllTermPopovers } from '@/features/glossary/popoverState';
import { clearStaleChunkGuard, recoverFromStaleChunkError } from './chunkRecovery';
import { sanitizeRedirectPath } from './redirect';

const routes: RouteRecordRaw[] = [
  {
    path: '/login',
    name: 'login',
    component: () => import('@/views/LoginView.vue'),
    meta: { public: true, title: 'Sign In' },
  },
  {
    path: '/',
    name: 'dashboard',
    component: () => import('@/views/DashboardView.vue'),
    meta: { title: 'Today' },
  },
  {
    path: '/readiness',
    name: 'readiness',
    component: () => import('@/views/ReadinessView.vue'),
    meta: { title: 'Readiness' },
  },
  {
    path: '/plans',
    name: 'plans',
    component: () => import('@/views/PlansView.vue'),
    meta: { title: 'Plans' },
  },
  {
    path: '/proposals',
    name: 'proposals',
    component: () => import('@/views/ProposalsView.vue'),
    meta: { title: 'Proposals' },
  },
  {
    path: '/activities',
    name: 'activities',
    component: () => import('@/views/ActivitiesView.vue'),
    meta: { title: 'Activities' },
  },
  {
    path: '/activities/:id',
    name: 'activity-detail',
    component: () => import('@/views/ActivityDetailView.vue'),
    meta: { title: 'Activity Detail' },
  },
  {
    path: '/coach',
    name: 'coach',
    component: () => import('@/views/CoachView.vue'),
    meta: { title: 'AI Coach' },
  },
  {
    path: '/glossary',
    name: 'glossary',
    component: () => import('@/views/GlossaryView.vue'),
    meta: { title: 'Glossary' },
  },
  {
    path: '/settings',
    name: 'settings',
    component: () => import('@/views/SettingsView.vue'),
    meta: { title: 'Settings' },
  },
  {
    path: '/:pathMatch(.*)*',
    redirect: '/',
  },
];

function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Scrolls smoothly (or instantly with reduced motion) to a hash anchor below the sticky topbar. */
export function scrollToRouteHash(hash: string): void {
  if (!hash || typeof document === 'undefined' || typeof window === 'undefined') {
    return;
  }
  const target = document.getElementById(hash.replace(/^#/, ''));
  if (!target) return;
  const top = Math.max(0, target.getBoundingClientRect().top + window.scrollY - 84);
  window.scrollTo({
    top,
    behavior: prefersReducedMotion() ? 'auto' : 'smooth',
  });
}

function resetScrollToTop(): void {
  if (typeof window !== 'undefined' && typeof window.scrollTo === 'function') {
    window.scrollTo({ top: 0 });
  }
}

/** Application Vue Router instance with auth bootstrap and redirect guards. */
export const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  routes,
});

router.beforeEach(async (to) => {
  const authStore = useAuthStore();
  if (!authStore.initialized) {
    await authStore.bootstrap();
  }

  const isPublic = to.meta['public'] === true;
  if (!isPublic && !authStore.isAuthenticated) {
    if (to.fullPath !== '/') {
      return { name: 'login', query: { redirect: to.fullPath } };
    }
    return { name: 'login' };
  }

  if (to.name === 'login' && authStore.isAuthenticated) {
    const safePath = sanitizeRedirectPath(to.query['redirect']);
    return safePath === '/' ? { name: 'dashboard' } : safePath;
  }

  return true;
});

router.afterEach((to, from) => {
  const pageTitle = typeof to.meta['title'] === 'string' ? to.meta['title'] : 'Switchback';
  document.title = `${pageTitle} — Switchback`;
  closeAllTermPopovers();
  clearStaleChunkGuard(to.fullPath);
  if (to.hash) {
    queueMicrotask(() => {
      scrollToRouteHash(to.hash);
    });
  } else if (from.matched.length > 0 && to.path !== from.path) {
    resetScrollToTop();
  }
});

router.onError((err, to) => {
  recoverFromStaleChunkError(err, to.fullPath);
});
