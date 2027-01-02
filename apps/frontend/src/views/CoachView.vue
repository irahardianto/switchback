<script setup lang="ts">
import { onMounted, onUnmounted, ref, useTemplateRef, watch } from 'vue';
import { useRoute } from 'vue-router';
import type { LocationQueryValue } from 'vue-router';
import { storeToRefs } from 'pinia';
import { MessageSquarePlus, PanelLeftClose, PanelLeftOpen } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseButton } from '@/components/ui';
import { CoachConversationList, CoachPanel, useCoachStore } from '@/features/coach';

const MAX_PROMPT_LENGTH = 2000;

const route = useRoute();
const store = useCoachStore();
const { conversations, activeConversationId, loadingList, hasMore } = storeToRefs(store);

const mobileHistoryOpen = ref(false);
const isMobileViewport = ref(false);
const historyToggleWrap = useTemplateRef<HTMLElement>('historyToggleWrap');

let mobileMediaQuery: MediaQueryList | null = null;
function syncMobileViewport(): void {
  isMobileViewport.value = mobileMediaQuery?.matches ?? false;
}

function closeMobileHistory(restoreFocus = false): void {
  mobileHistoryOpen.value = false;
  if (restoreFocus) {
    historyToggleWrap.value?.querySelector('button')?.focus({ preventScroll: true });
  }
}

function onHistoryKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && mobileHistoryOpen.value) {
    event.preventDefault();
    event.stopPropagation();
    closeMobileHistory(true);
  }
}

watch(mobileHistoryOpen, (open) => {
  if (typeof document === 'undefined') return;
  if (open) {
    document.addEventListener('keydown', onHistoryKeydown);
  } else {
    document.removeEventListener('keydown', onHistoryKeydown);
  }
});

onMounted(() => {
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    mobileMediaQuery = window.matchMedia('(max-width: 767px)');
    syncMobileViewport();
    mobileMediaQuery.addEventListener('change', syncMobileViewport);
  }
});

onUnmounted(() => {
  if (typeof document !== 'undefined') {
    document.removeEventListener('keydown', onHistoryKeydown);
  }
  mobileMediaQuery?.removeEventListener('change', syncMobileViewport);
});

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
  closeMobileHistory(false);
  await store.selectConversation(conversationId);
}

function handleCreateConversation(): void {
  closeMobileHistory(false);
  store.startNewConversation();
}

async function handleDeleteConversation(conversationId: string): Promise<void> {
  await store.deleteConversation(conversationId);
}
</script>

<template>
  <AppShell title="AI Coach" flush>
    <div class="sb-coach-view">
      <div class="sb-coach-view__header">
        <div class="sb-coach-view__title-row">
          <h1 class="sb-coach-view__heading">AI Coach</h1>
          <p class="sb-coach-view__subtitle">
            Evidence-backed training guidance, inline plan diffs, and form cues.
          </p>
        </div>

        <div ref="historyToggleWrap" class="sb-coach-view__mobile-actions">
          <BaseButton
            variant="ghost"
            size="sm"
            class="sb-coach-view__mobile-new"
            aria-label="Start new conversation"
            @click="handleCreateConversation"
          >
            <template #leading>
              <MessageSquarePlus :size="15" aria-hidden="true" />
            </template>
            New
          </BaseButton>

          <BaseButton
            variant="secondary"
            size="sm"
            class="sb-coach-view__history-toggle"
            :aria-expanded="mobileHistoryOpen"
            aria-controls="coach-history-sidebar"
            @click="mobileHistoryOpen = !mobileHistoryOpen"
          >
            <template #leading>
              <PanelLeftClose v-if="mobileHistoryOpen" :size="15" aria-hidden="true" />
              <PanelLeftOpen v-else :size="15" aria-hidden="true" />
            </template>
            History
          </BaseButton>
        </div>
      </div>

      <div class="sb-coach-view__frame">
        <div
          v-if="mobileHistoryOpen"
          class="sb-coach-view__mobile-backdrop"
          aria-hidden="true"
          @click="closeMobileHistory(true)"
        />

        <div
          id="coach-history-sidebar"
          :class="['sb-coach-view__sidebar', { 'sb-coach-view__sidebar--open': mobileHistoryOpen }]"
          :inert="isMobileViewport && !mobileHistoryOpen"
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
  flex: 1;
  min-height: 0;
  height: 100%;
  overflow: hidden;
}

.sb-coach-view__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-1-5) var(--space-3);
  background-color: var(--bg-surface);
  border-bottom: 1px solid var(--border-hairline);
  flex-shrink: 0;
}

.sb-coach-view__title-row {
  display: flex;
  align-items: baseline;
  gap: var(--space-3);
  min-width: 0;
}

.sb-coach-view__heading {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
  white-space: nowrap;
  scroll-margin-top: var(--topbar-height);
}

.sb-coach-view__subtitle {
  display: none;
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-coach-view__mobile-actions {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  flex-shrink: 0;
}

.sb-coach-view__frame {
  position: relative;
  display: flex;
  flex: 1;
  min-height: 0;
  background-color: var(--bg-surface);
  overflow: hidden;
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
  width: min(280px, 84vw);
  transform: translateX(-100%);
  transition: transform var(--duration-normal) var(--ease-out-expo);
  box-shadow: var(--shadow-md);
}

.sb-coach-view__sidebar--open {
  transform: translateX(0);
}

.sb-coach-view__thread {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  min-height: 0;
  height: 100%;
  overflow: hidden;
}

@media (min-width: 768px) {
  .sb-coach-view__header {
    padding: var(--space-2-5) var(--space-5);
  }

  .sb-coach-view__heading {
    font-size: var(--text-h2);
  }

  .sb-coach-view__mobile-actions,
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
  .sb-coach-view__header {
    padding: var(--space-2-5) var(--space-6);
  }

  .sb-coach-view__subtitle {
    display: block;
  }
}
</style>
