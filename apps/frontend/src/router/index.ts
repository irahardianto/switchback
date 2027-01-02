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

router.afterEach((to) => {
  const pageTitle = typeof to.meta['title'] === 'string' ? to.meta['title'] : 'Switchback';
  document.title = `${pageTitle} — Switchback`;
  closeAllTermPopovers();
  clearStaleChunkGuard(to.fullPath);
});

router.onError((err, to) => {
  recoverFromStaleChunkError(err, to.fullPath);
});
