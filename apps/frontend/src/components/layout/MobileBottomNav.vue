<script setup lang="ts">
import { useRoute } from 'vue-router';
import {
  Activity,
  CalendarRange,
  HeartPulse,
  LayoutDashboard,
  MessageSquare,
} from 'lucide-vue-next';

const route = useRoute();

const items = [
  { label: 'Today', to: '/', icon: LayoutDashboard },
  { label: 'Readiness', to: '/readiness', icon: HeartPulse },
  { label: 'Plans', to: '/plans', icon: CalendarRange },
  { label: 'Activities', to: '/activities', icon: Activity },
  { label: 'Coach', to: '/coach', icon: MessageSquare },
] as const;

function isActive(to: string): boolean {
  if (to === '/') return route.path === '/';
  return route.path === to || route.path.startsWith(`${to}/`);
}
</script>

<template>
  <nav class="sb-bottom-nav" aria-label="Mobile quick navigation">
    <RouterLink
      v-for="item in items"
      :key="item.to"
      :to="item.to"
      :aria-current="isActive(item.to) ? 'page' : undefined"
      :class="['sb-bottom-nav__item', { 'sb-bottom-nav__item--active': isActive(item.to) }]"
    >
      <component :is="item.icon" :size="20" aria-hidden="true" />
      <span class="sb-bottom-nav__label">{{ item.label }}</span>
    </RouterLink>
  </nav>
</template>

<style scoped>
.sb-bottom-nav {
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: var(--z-fixed);
  display: grid;
  grid-template-columns: repeat(5, 1fr);
  height: calc(var(--bottom-nav-height) + var(--safe-bottom));
  padding-bottom: var(--safe-bottom);
  background-color: var(--bg-surface);
  border-top: 1px solid var(--border-hairline);
}

.sb-bottom-nav__item {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  min-height: var(--space-11);
  color: var(--text-muted);
  text-decoration: none;
  font-size: 0.6875rem;
  font-weight: 500;
  transition: var(--transition-colors);
}

.sb-bottom-nav__item--active {
  color: var(--brand-primary);
  font-weight: 600;
}

.sb-bottom-nav__label {
  white-space: nowrap;
}

@media (min-width: 768px) {
  .sb-bottom-nav {
    display: none;
  }
}
</style>
