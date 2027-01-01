<script setup lang="ts">
import { ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import type { LocationQueryValue } from 'vue-router';
import { storeToRefs } from 'pinia';
import { PanelLeftClose, PanelLeftOpen } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseButton } from '@/components/ui';
import { CoachConversationList, CoachPanel, useCoachStore } from '@/features/coach';

const MAX_PROMPT_LENGTH = 2000;

const route = useRoute();
const store = useCoachStore();
const { conversations, activeConversationId, loadingList, hasMore } = storeToRefs(store);

const mobileHistoryOpen = ref(false);

function readQueryString(value: LocationQueryValue | LocationQueryValue[] | undefined): string {
  const raw = Array.isArray(value) ? value[0] : value;
  return typeof raw === 'string' ? raw.trim() : '';
}

function resolveContextTitle(context: string, proposalId: string): string | undefined {
  if (context === 'plans') return 'Plan Builder';
  if (proposalId) return 'Proposal Discussion';
  if (context) {
    return context
      .replace(/[-_]+/g, ' ')
      .replace(/\b\w/g, (ch) => ch.toUpperCase())
      .slice(0, 64);
  }
  return undefined;
}

let lastAppliedQueryKey = '';

watch(
  () =>
    [
      readQueryString(route.query['conversation_id']),
      readQueryString(route.query['proposal_id']),
      readQueryString(route.query['context']),
      readQueryString(route.query['prompt']).slice(0, MAX_PROMPT_LENGTH),
    ] as const,
  async ([conversationId, proposalId, context, prompt]) => {
    if (!conversationId && !proposalId && !context && !prompt) {
      return;
    }
    const queryKey = `${conversationId}|${proposalId}|${context}|${prompt}`;
    if (queryKey === lastAppliedQueryKey) {
      return;
    }
    lastAppliedQueryKey = queryKey;

    if (conversationId) {
      await store.selectConversation(conversationId);
      if (prompt) {
        store.setDraftPrompt(prompt);
      }
      return;
    }

    const effectivePrompt =
      prompt ||
      (proposalId ? 'Help me review and understand this adaptive training proposal.' : '');
    const title = resolveContextTitle(context, proposalId);
    store.openWithContext(effectivePrompt, {
      ...(proposalId ? { proposalId } : {}),
      ...(title ? { title } : {}),
    });
  },
  { immediate: true },
);

async function handleSelectConversation(conversationId: string): Promise<void> {
  mobileHistoryOpen.value = false;
  await store.selectConversation(conversationId);
}

function handleCreateConversation(): void {
  mobileHistoryOpen.value = false;
  store.startNewConversation();
}

async function handleDeleteConversation(conversationId: string): Promise<void> {
  await store.deleteConversation(conversationId);
}
</script>

<template>
  <AppShell title="AI Coach">
    <div class="sb-coach-view">
      <div class="sb-coach-view__header">
        <div class="sb-coach-view__title-row">
          <h1 class="sb-coach-view__heading">AI Coach</h1>
          <p class="sb-coach-view__subtitle">
            Evidence-backed training guidance, inline plan diffs, and form cues.
          </p>
        </div>

        <BaseButton
          variant="secondary"
          size="sm"
          class="sb-coach-view__history-toggle"
          :aria-expanded="mobileHistoryOpen"
          aria-controls="coach-history-sidebar"
          @click="mobileHistoryOpen = !mobileHistoryOpen"
        >
          <template #leading>
            <PanelLeftClose v-if="mobileHistoryOpen" :size="16" aria-hidden="true" />
            <PanelLeftOpen v-else :size="16" aria-hidden="true" />
          </template>
          History
        </BaseButton>
      </div>

      <div class="sb-coach-view__frame">
        <div
          v-if="mobileHistoryOpen"
          class="sb-coach-view__mobile-backdrop"
          aria-hidden="true"
          @click="mobileHistoryOpen = false"
        />

        <div
          id="coach-history-sidebar"
          :class="['sb-coach-view__sidebar', { 'sb-coach-view__sidebar--open': mobileHistoryOpen }]"
        >
          <CoachConversationList
            :conversations="conversations"
            :active-conversation-id="activeConversationId"
            :loading="loadingList"
            :has-more="hasMore"
            @select="handleSelectConversation"
            @create="handleCreateConversation"
            @delete="handleDeleteConversation"
            @load-more="store.loadMoreConversations()"
          />
        </div>

        <div class="sb-coach-view__thread">
          <CoachPanel />
        </div>
      </div>
    </div>
  </AppShell>
</template>

<style scoped>
.sb-coach-view {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  height: calc(
    100svh - var(--topbar-height) - var(--bottom-nav-height) - var(--safe-bottom) - var(--space-11)
  );
  height: calc(
    100dvh - var(--topbar-height) - var(--bottom-nav-height) - var(--safe-bottom) - var(--space-11)
  );
  min-height: 400px;
}

.sb-coach-view__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2) var(--space-3);
  flex-shrink: 0;
}

.sb-coach-view__title-row {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
  min-width: 0;
}

.sb-coach-view__heading {
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
  scroll-margin-top: var(--topbar-height);
}

.sb-coach-view__subtitle {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-coach-view__frame {
  position: relative;
  display: flex;
  flex: 1;
  min-height: 0;
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-lg);
  background-color: var(--bg-surface);
  overflow: hidden;
  box-shadow: var(--shadow-xs);
}

.sb-coach-view__mobile-backdrop {
  position: absolute;
  inset: 0;
  z-index: var(--z-raised);
  background-color: var(--bg-backdrop);
}

.sb-coach-view__sidebar {
  position: absolute;
  top: 0;
  bottom: 0;
  left: 0;
  z-index: var(--z-dropdown);
  width: min(260px, 82vw);
  transform: translateX(-100%);
  transition: transform var(--duration-normal) var(--ease-out-expo);
  box-shadow: var(--shadow-md);
}

.sb-coach-view__sidebar--open {
  transform: translateX(0);
}

.sb-coach-view__thread {
  flex: 1;
  min-width: 0;
  height: 100%;
}

@media (min-width: 768px) {
  .sb-coach-view {
    gap: var(--space-4);
    height: calc(100svh - var(--topbar-height) - var(--space-14));
    height: calc(100dvh - var(--topbar-height) - var(--space-14));
    min-height: 520px;
  }

  .sb-coach-view__title-row {
    gap: var(--space-1);
  }

  .sb-coach-view__history-toggle,
  .sb-coach-view__mobile-backdrop {
    display: none;
  }

  .sb-coach-view__sidebar {
    position: static;
    width: var(--sidebar-width);
    flex-shrink: 0;
    transform: none;
    box-shadow: none;
    z-index: auto;
  }
}

@media (min-width: 1024px) {
  .sb-coach-view {
    height: calc(100svh - var(--topbar-height) - var(--space-7) - var(--space-10));
    height: calc(100dvh - var(--topbar-height) - var(--space-7) - var(--space-10));
  }
}
</style>
