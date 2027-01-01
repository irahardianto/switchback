<script setup lang="ts">
interface Props {
  size?: number | undefined;
  showWordmark?: boolean | undefined;
}

withDefaults(defineProps<Props>(), {
  size: 32,
  showWordmark: false,
});
</script>

<template>
  <span class="sb-logo">
    <svg
      :width="size"
      :height="size"
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
      class="sb-logo__mark"
    >
      <rect
        x="0.5"
        y="0.5"
        width="31"
        height="31"
        rx="7.5"
        fill="var(--brand-soft)"
        stroke="var(--border-hairline)"
      />
      <path
        d="M5 23C10 21 15 24 27 19"
        stroke="var(--contour-stroke)"
        stroke-opacity="0.22"
        stroke-width="1"
      />
      <path
        d="M5 13C12 10 18 14 27 8.5"
        stroke="var(--contour-stroke)"
        stroke-opacity="0.22"
        stroke-width="1"
      />
      <path
        d="M8.5 24L18.5 18.5C20.2 17.6 20.2 15.2 18.5 14.3L13.5 11.7C11.8 10.8 11.8 8.4 13.5 7.5L22 7.5"
        stroke="var(--brand-primary)"
        stroke-width="2.2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <circle cx="22.5" cy="7.5" r="2" fill="var(--brand-primary)" />
    </svg>
    <span v-if="showWordmark" class="sb-logo__wordmark">Switchback</span>
  </span>
</template>

<style scoped>
.sb-logo {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2-5);
}

.sb-logo__mark {
  display: block;
  flex-shrink: 0;
}

.sb-logo__wordmark {
  font-family: var(--font-display);
  font-size: 1rem;
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
  white-space: nowrap;
}
</style>
