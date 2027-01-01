<script setup lang="ts">
interface Props {
  title: string;
  description?: string | undefined;
}

defineProps<Props>();
</script>

<template>
  <div class="sb-empty">
    <svg
      class="sb-empty__motif"
      width="120"
      height="80"
      viewBox="0 0 120 80"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <rect
        x="8"
        y="8"
        width="104"
        height="64"
        rx="28"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-empty)"
        stroke-width="1.25"
      />
      <rect
        x="20"
        y="16"
        width="80"
        height="48"
        rx="22"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-empty)"
        stroke-width="1.25"
      />
      <rect
        x="32"
        y="24"
        width="56"
        height="32"
        rx="16"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-empty)"
        stroke-width="1.25"
      />
      <rect
        x="45"
        y="31"
        width="30"
        height="18"
        rx="9"
        stroke="var(--contour-stroke)"
        stroke-opacity="var(--contour-opacity-empty)"
        stroke-width="1.25"
      />
      <path
        d="M28 62C42 54 48 48 58 43C65 39 58 32 69 27"
        stroke="var(--brand-primary)"
        stroke-opacity="0.35"
        stroke-width="1.5"
        stroke-dasharray="3 4"
        stroke-linecap="round"
      />
      <circle
        cx="70"
        cy="26"
        r="3"
        fill="var(--bg-surface)"
        stroke="var(--brand-primary)"
        stroke-width="1.5"
      />
    </svg>

    <h3 class="sb-empty__title">{{ title }}</h3>
    <p v-if="description" class="sb-empty__desc">{{ description }}</p>

    <div v-if="$slots.action" class="sb-empty__action">
      <slot name="action" />
    </div>
  </div>
</template>

<style scoped>
.sb-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  text-align: center;
  padding: var(--space-8) var(--space-5);
}

.sb-empty__motif {
  margin-bottom: var(--space-4);
}

.sb-empty__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
  margin: 0;
}

.sb-empty__desc {
  margin: var(--space-2) 0 0;
  max-width: 38ch;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-empty__action {
  margin-top: var(--space-5);
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: var(--space-2);
}
</style>
