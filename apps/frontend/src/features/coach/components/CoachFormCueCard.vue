<script setup lang="ts">
import { computed } from 'vue';
import { ExternalLink, Play, ShieldAlert } from 'lucide-vue-next';
import { sanitizeYoutubeSearchUrl } from '../types';
import type { CoachFormCue } from '../types';

interface Props {
  cue: CoachFormCue;
}

const props = defineProps<Props>();

const safeYoutubeUrl = computed(() => sanitizeYoutubeSearchUrl(props.cue.youtube_search_url));
</script>

<template>
  <article class="sb-form-cue" :aria-label="`Form cues for ${cue.exercise}`">
    <div class="sb-form-cue__header">
      <span class="sb-form-cue__eyebrow">Biomechanical Form Cues</span>
      <h4 class="sb-form-cue__title">{{ cue.exercise }}</h4>
    </div>

    <ul v-if="cue.cues.length > 0" class="sb-form-cue__list">
      <li v-for="(item, idx) in cue.cues" :key="`${cue.exercise}-${idx}`" class="sb-form-cue__item">
        {{ item }}
      </li>
    </ul>

    <a
      v-if="safeYoutubeUrl"
      :href="safeYoutubeUrl"
      target="_blank"
      rel="noopener noreferrer"
      class="sb-form-cue__link"
    >
      <span class="sb-form-cue__play" aria-hidden="true">
        <Play :size="12" />
      </span>
      <span class="sb-form-cue__link-text">Search form cue: {{ cue.exercise }}</span>
      <ExternalLink :size="13" class="sb-form-cue__ext" aria-hidden="true" />
    </a>

    <p v-else class="sb-form-cue__blocked" role="status">
      <ShieldAlert :size="13" aria-hidden="true" />
      <span>External video search link omitted for safety.</span>
    </p>
  </article>
</template>

<style scoped>
.sb-form-cue {
  display: flex;
  flex-direction: column;
  gap: var(--space-2-5);
  padding: var(--space-3-5);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
}

.sb-form-cue__header {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
}

.sb-form-cue__eyebrow {
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-form-cue__title {
  font-family: var(--font-display);
  font-size: var(--text-h4);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-form-cue__list {
  margin: 0;
  padding-left: var(--space-4);
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.sb-form-cue__item {
  font-size: var(--text-body-sm);
  line-height: 1.45;
  color: var(--text-secondary);
}

.sb-form-cue__link {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  width: fit-content;
  max-width: 100%;
  min-height: 36px;
  padding: var(--space-1-5) var(--space-3);
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-surface);
  color: var(--brand-text);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 600;
  text-decoration: none;
  transition: var(--transition-colors);
}

.sb-form-cue__link:hover {
  background-color: var(--brand-soft);
  border-color: var(--brand-primary);
}

.sb-form-cue__play {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: var(--radius-pill);
  background-color: var(--brand-soft);
  color: var(--brand-primary);
  flex-shrink: 0;
}

.sb-form-cue__link-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sb-form-cue__ext {
  color: var(--text-muted);
  flex-shrink: 0;
}

.sb-form-cue__blocked {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  margin: 0;
  font-size: var(--text-caption);
  color: var(--text-muted);
}

@media (pointer: coarse) {
  .sb-form-cue__link {
    min-height: var(--space-11);
  }
}
</style>
