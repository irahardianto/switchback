<script setup lang="ts">
import { useTemplateRef } from 'vue';
import type { ProposalFilterStatus } from '../types';

interface Props {
  active: ProposalFilterStatus;
  pendingCount: number;
  acceptedCount: number;
  dismissedCount: number;
  totalCount: number;
}

const props = defineProps<Props>();

const emit = defineEmits<{
  'update:active': [filter: ProposalFilterStatus];
}>();

const tabButtons = useTemplateRef<HTMLButtonElement[]>('tabButtons');

interface TabItem {
  readonly id: ProposalFilterStatus;
  readonly label: string;
  readonly count: number;
}

function getTabs(): readonly TabItem[] {
  return [
    { id: 'pending', label: 'Pending', count: props.pendingCount },
    { id: 'accepted', label: 'Accepted', count: props.acceptedCount },
    { id: 'dismissed', label: 'Dismissed', count: props.dismissedCount },
    { id: 'all', label: 'All', count: props.totalCount },
  ];
}

function onKeydown(event: KeyboardEvent, currentIndex: number): void {
  const tabs = getTabs();
  let nextIndex: number | null = null;
  if (event.key === 'ArrowRight') {
    nextIndex = (currentIndex + 1) % tabs.length;
  } else if (event.key === 'ArrowLeft') {
    nextIndex = (currentIndex - 1 + tabs.length) % tabs.length;
  } else if (event.key === 'Home') {
    nextIndex = 0;
  } else if (event.key === 'End') {
    nextIndex = tabs.length - 1;
  }
  if (nextIndex === null) return;
  event.preventDefault();
  const nextTab = tabs[nextIndex];
  if (!nextTab) return;
  emit('update:active', nextTab.id);
  tabButtons.value?.[nextIndex]?.focus();
}
</script>

<template>
  <div class="sb-prop-tabs" role="tablist" aria-label="Proposal status filter">
    <button
      v-for="(tab, index) in getTabs()"
      :key="tab.id"
      ref="tabButtons"
      type="button"
      role="tab"
      :aria-selected="active === tab.id"
      :tabindex="active === tab.id ? 0 : -1"
      :class="['sb-prop-tab', { 'sb-prop-tab--active': active === tab.id }]"
      @click="emit('update:active', tab.id)"
      @keydown="onKeydown($event, index)"
    >
      <span>{{ tab.label }}</span>
      <span class="font-telemetry sb-prop-tab__count">{{ tab.count }}</span>
    </button>
  </div>
</template>

<style scoped>
.sb-prop-tabs {
  display: flex;
  flex-wrap: nowrap;
  gap: var(--space-1);
  overflow-x: auto;
  overflow-y: hidden;
  -webkit-overflow-scrolling: touch;
  scrollbar-width: none;
  border-bottom: 1px solid var(--border-hairline);
}

.sb-prop-tabs::-webkit-scrollbar {
  display: none;
}

.sb-prop-tab {
  position: relative;
  display: inline-flex;
  flex-shrink: 0;
  align-items: center;
  gap: var(--space-1-5);
  min-height: var(--space-11);
  padding: 0 var(--space-2-5);
  border: 0;
  background: transparent;
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: var(--transition-colors);
}

@media (min-width: 640px) {
  .sb-prop-tab {
    padding: 0 var(--space-3-5);
  }
}

.sb-prop-tab:hover {
  color: var(--text-primary);
  background-color: var(--bg-hover);
}

.sb-prop-tab--active {
  color: var(--brand-text);
  font-weight: 600;
}

.sb-prop-tab--active::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 2px;
  background-color: var(--brand-primary);
}

.sb-prop-tab__count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  height: 20px;
  padding: 0 6px;
  border-radius: var(--radius-pill);
  background-color: var(--bg-muted);
  font-size: 0.6875rem;
  font-weight: 600;
  color: var(--text-secondary);
}

.sb-prop-tab--active .sb-prop-tab__count {
  background-color: var(--brand-soft);
  color: var(--brand-text);
}
</style>
