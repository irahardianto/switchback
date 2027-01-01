<script setup lang="ts">
import { RouterView } from 'vue-router';
</script>

<template>
  <div class="sb-app-root">
    <RouterView v-slot="{ Component, route }">
      <!-- Simultaneous transition (NO mode="out-in") for Tailwind v4 @layer safety. -->
      <Transition name="route-fade">
        <component :is="Component" :key="route.path" />
      </Transition>
    </RouterView>
  </div>
</template>

<style scoped>
.sb-app-root {
  position: relative;
  min-height: 100svh;
  background-color: var(--bg-canvas);
}
</style>
