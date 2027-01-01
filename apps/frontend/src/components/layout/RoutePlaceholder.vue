<script setup lang="ts">
import { BaseBadge, BaseCard, BaseEmptyState } from '@/components/ui';
import AppShell from './AppShell.vue';

interface Props {
  title: string;
  description: string;
  waveLabel?: string | undefined;
}

withDefaults(defineProps<Props>(), {
  waveLabel: 'Wave 4 Slice',
});
</script>

<template>
  <AppShell :title="title">
    <div class="sb-placeholder">
      <div class="sb-placeholder__header">
        <h1 class="sb-placeholder__heading">{{ title }}</h1>
        <BaseBadge tone="brand" dot>{{ waveLabel }}</BaseBadge>
      </div>
      <BaseCard>
        <BaseEmptyState :title="title" :description="description" />
      </BaseCard>
    </div>
  </AppShell>
</template>

<style scoped>
.sb-placeholder {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.sb-placeholder__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.sb-placeholder__heading {
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}
</style>
