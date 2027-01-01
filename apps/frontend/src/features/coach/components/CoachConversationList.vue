<script setup lang="ts">
import { ref } from 'vue';
import { MessageSquarePlus, Trash2 } from 'lucide-vue-next';
import { BaseButton, SkeletonLoader } from '@/components/ui';
import { formatShortDate } from '@/lib/format';
import type { ConversationSummary } from '../types';

interface Props {
  conversations: readonly ConversationSummary[];
  activeConversationId: string | null;
  loading?: boolean | undefined;
  hasMore?: boolean | undefined;
}

withDefaults(defineProps<Props>(), {
  loading: false,
  hasMore: false,
});

const emit = defineEmits<{
  select: [conversationId: string];
  create: [];
  delete: [conversationId: string];
  loadMore: [];
}>();

const confirmingDeleteId = ref<string | null>(null);

function handleDeleteClick(conversationId: string): void {
  if (confirmingDeleteId.value === conversationId) {
    confirmingDeleteId.value = null;
    emit('delete', conversationId);
  } else {
    confirmingDeleteId.value = conversationId;
  }
}

function cancelConfirm(): void {
  confirmingDeleteId.value = null;
}
</script>

<template>
  <aside class="sb-conv-list" aria-label="Conversation history">
    <div class="sb-conv-list__header">
      <h2 class="sb-conv-list__title">History</h2>
      <BaseButton variant="primary" size="sm" @click="emit('create')">
        <template #leading>
          <MessageSquarePlus :size="14" aria-hidden="true" />
        </template>
        New Chat
      </BaseButton>
    </div>

    <div class="sb-conv-list__scroll">
      <div v-if="loading && conversations.length === 0" class="sb-conv-list__skeletons">
        <SkeletonLoader variant="text" :lines="2" label="Loading conversations" />
        <SkeletonLoader variant="text" :lines="2" label="Loading conversations" />
      </div>

      <p v-else-if="conversations.length === 0" class="sb-conv-list__empty">
        No past threads yet. Start a conversation to review readiness, plans, or pacing.
      </p>

      <ul v-else class="sb-conv-list__items">
        <li
          v-for="conv in conversations"
          :key="conv.conversation_id"
          :class="[
            'sb-conv-item',
            { 'sb-conv-item--active': conv.conversation_id === activeConversationId },
          ]"
        >
          <button
            type="button"
            class="sb-conv-item__select"
            :aria-current="conv.conversation_id === activeConversationId ? 'true' : undefined"
            @click="emit('select', conv.conversation_id)"
          >
            <span class="sb-conv-item__title">{{ conv.title }}</span>
            <span class="sb-conv-item__meta font-telemetry">
              {{ formatShortDate(conv.updated_at) }} · {{ conv.message_count }} msg
            </span>
          </button>

          <div class="sb-conv-item__actions">
            <button
              v-if="confirmingDeleteId === conv.conversation_id"
              type="button"
              class="sb-conv-item__confirm-btn"
              :aria-label="`Confirm delete ${conv.title}`"
              @click="handleDeleteClick(conv.conversation_id)"
              @blur="cancelConfirm"
            >
              Delete?
            </button>
            <button
              v-else
              type="button"
              class="sb-conv-item__delete"
              :aria-label="`Delete conversation ${conv.title}`"
              title="Delete conversation"
              @click="handleDeleteClick(conv.conversation_id)"
            >
              <Trash2 :size="14" aria-hidden="true" />
            </button>
          </div>
        </li>
      </ul>

      <div v-if="hasMore" class="sb-conv-list__more">
        <BaseButton variant="ghost" size="sm" :loading="loading" @click="emit('loadMore')">
          Load older threads
        </BaseButton>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.sb-conv-list {
  display: flex;
  flex-direction: column;
  height: 100%;
  background-color: var(--bg-surface);
  border-right: 1px solid var(--border-hairline);
}

.sb-conv-list__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-3-5) var(--space-4);
  border-bottom: 1px solid var(--border-hairline);
  flex-shrink: 0;
}

.sb-conv-list__title {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-conv-list__scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: var(--space-2);
}

.sb-conv-list__skeletons {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
  padding: var(--space-2);
}

.sb-conv-list__empty {
  margin: var(--space-4) var(--space-2);
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-muted);
}

.sb-conv-list__items {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.sb-conv-item {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--space-1);
  border-radius: var(--radius-md);
  transition: var(--transition-colors);
}

.sb-conv-item:hover {
  background-color: var(--bg-hover);
}

.sb-conv-item--active {
  background-color: var(--brand-soft);
}

.sb-conv-item--active::before {
  content: '';
  position: absolute;
  left: 0;
  top: 8px;
  bottom: 8px;
  width: 2.5px;
  border-radius: var(--radius-pill);
  background-color: var(--brand-primary);
}

.sb-conv-item__select {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--space-0-5);
  padding: var(--space-2) var(--space-2-5);
  border: 0;
  background: transparent;
  text-align: left;
  cursor: pointer;
}

.sb-conv-item__title {
  width: 100%;
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 600;
  color: var(--text-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sb-conv-item--active .sb-conv-item__title {
  color: var(--brand-text);
}

.sb-conv-item__meta {
  font-size: 0.6875rem;
  color: var(--text-muted);
}

.sb-conv-item__actions {
  flex-shrink: 0;
  padding-right: var(--space-1);
}

.sb-conv-item__delete {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  border: 0;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}

.sb-conv-item__delete:hover {
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
}

.sb-conv-item__confirm-btn {
  padding: var(--space-1) var(--space-2);
  border: 1px solid var(--signal-rest);
  border-radius: var(--radius-xs);
  background-color: var(--signal-rest-soft);
  color: var(--signal-rest-text);
  font-family: var(--font-body);
  font-size: 0.6875rem;
  font-weight: 600;
  cursor: pointer;
}

.sb-conv-list__more {
  display: flex;
  justify-content: center;
  padding-top: var(--space-2);
}

@media (pointer: coarse), (max-width: 767px) {
  .sb-conv-item__delete {
    min-width: var(--space-11);
    min-height: var(--space-11);
  }

  .sb-conv-item__confirm-btn {
    min-width: var(--space-11);
    min-height: var(--space-11);
  }
}
</style>
