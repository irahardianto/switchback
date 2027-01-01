<script setup lang="ts">
export type SkeletonVariant = 'text' | 'metric' | 'card' | 'chart' | 'table-row' | 'rect';

interface Props {
  variant?: SkeletonVariant | undefined;
  lines?: number | undefined;
  width?: string | undefined;
  height?: string | undefined;
  label?: string | undefined;
}

withDefaults(defineProps<Props>(), {
  variant: 'text',
  lines: 3,
  width: '100%',
  height: '240px',
  label: 'Loading content',
});
</script>

<template>
  <div class="sb-skel-wrap" role="status" aria-busy="true" :aria-label="label">
    <template v-if="variant === 'text'">
      <div
        v-for="idx in lines"
        :key="idx"
        class="sb-skel sb-skel--line"
        :style="{ width: idx === lines && lines > 1 ? '68%' : '100%' }"
      />
    </template>

    <template v-else-if="variant === 'metric'">
      <div class="sb-skel sb-skel--eyebrow" />
      <div class="sb-skel sb-skel--value" />
      <div class="sb-skel sb-skel--pill" />
    </template>

    <template v-else-if="variant === 'card'">
      <div class="sb-skel-card">
        <div class="sb-skel sb-skel--heading" />
        <div class="sb-skel sb-skel--line" />
        <div class="sb-skel sb-skel--line" />
        <div class="sb-skel sb-skel--line sb-skel--short" />
      </div>
    </template>

    <template v-else-if="variant === 'chart'">
      <div class="sb-skel sb-skel--chart" :style="{ height }" />
    </template>

    <template v-else-if="variant === 'table-row'">
      <div class="sb-skel-row">
        <div class="sb-skel sb-skel--cell-sm" />
        <div class="sb-skel sb-skel--cell-lg" />
        <div class="sb-skel sb-skel--cell-md" />
        <div class="sb-skel sb-skel--cell-sm" />
      </div>
    </template>

    <template v-else>
      <div class="sb-skel" :style="{ width, height }" />
    </template>
  </div>
</template>

<style scoped>
.sb-skel-wrap {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-skel {
  position: relative;
  overflow: hidden;
  background-color: var(--bg-muted);
  border-radius: var(--radius-sm);
}

.sb-skel::after {
  content: '';
  position: absolute;
  inset: 0;
  background: linear-gradient(90deg, transparent, var(--skeleton-sheen), transparent);
  animation: skeleton-shimmer 1.4s ease-in-out infinite;
}

.sb-skel--line {
  height: 14px;
}

.sb-skel--short {
  width: 68%;
}

.sb-skel--eyebrow {
  width: 44%;
  height: 10px;
}

.sb-skel--value {
  width: 62%;
  height: 32px;
}

.sb-skel--pill {
  width: 48px;
  height: 18px;
  border-radius: var(--radius-pill);
}

.sb-skel-card {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-5);
  background-color: var(--bg-surface);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-lg);
}

.sb-skel--heading {
  width: 52%;
  height: 20px;
}

.sb-skel--chart {
  width: 100%;
  border-radius: var(--radius-md);
}

.sb-skel-row {
  display: flex;
  align-items: center;
  gap: var(--space-4);
  height: 48px;
  padding: 0 var(--space-3);
}

.sb-skel--cell-sm {
  width: 64px;
  height: 14px;
}

.sb-skel--cell-md {
  width: 112px;
  height: 14px;
}

.sb-skel--cell-lg {
  flex: 1;
  height: 14px;
}

@media (prefers-reduced-motion: reduce) {
  .sb-skel::after {
    animation: none !important;
    transform: none !important;
    opacity: 0 !important;
  }
}
</style>
