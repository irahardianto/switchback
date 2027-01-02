<script setup lang="ts">
import { computed } from 'vue';
import { BaseBadge, BaseCard } from '@/components/ui';
import { GLOSSARY_CATEGORIES } from '../data';
import { getGlossaryTerm } from '../search';
import type { GlossaryEntry, GlossaryTermId } from '../types';

interface Props {
  entry: GlossaryEntry;
  highlighted?: boolean | undefined;
}

const props = withDefaults(defineProps<Props>(), {
  highlighted: false,
});

const emit = defineEmits<{
  selectRelated: [termId: GlossaryTermId];
}>();

const categoryLabel = computed(
  () =>
    GLOSSARY_CATEGORIES.find((c) => c.id === props.entry.category)?.label ?? props.entry.category,
);

const relatedEntries = computed(() => props.entry.relatedIds.map((id) => getGlossaryTerm(id)));
</script>

<template>
  <article
    :id="entry.id"
    :class="['sb-glossary-term', { 'sb-glossary-term--highlighted': highlighted }]"
    tabindex="-1"
  >
    <BaseCard :accent="highlighted ? 'brand' : undefined">
      <template #header>
        <div class="sb-glossary-term__header">
          <h3 class="sb-glossary-term__title-wrap">
            <span class="font-telemetry sb-glossary-term__code">{{ entry.shortLabel }}</span>
            <span class="sb-glossary-term__title">{{ entry.fullName }}</span>
          </h3>

          <div class="sb-glossary-term__meta">
            <span v-if="entry.unit" class="font-telemetry sb-glossary-term__unit">
              {{ entry.unit }}
            </span>
            <BaseBadge tone="neutral">{{ categoryLabel }}</BaseBadge>
          </div>
        </div>
      </template>

      <div class="sb-glossary-term__body">
        <div class="sb-glossary-term__section">
          <h4 class="sb-glossary-term__subhead">What it is</h4>
          <p
            v-for="(para, idx) in entry.detailedExplanation"
            :key="idx"
            class="sb-glossary-term__para prose-measure"
          >
            {{ para }}
          </p>
        </div>

        <div v-if="entry.formulaNote" class="sb-glossary-term__formula">
          <span class="sb-glossary-term__formula-label">Model / Formula</span>
          <code class="font-telemetry sb-glossary-term__formula-code">{{ entry.formulaNote }}</code>
        </div>

        <div class="sb-glossary-term__columns">
          <div class="sb-glossary-term__section">
            <h4 class="sb-glossary-term__subhead">What factors impact it</h4>
            <ul class="sb-glossary-term__list">
              <li v-for="factor in entry.impactFactors" :key="factor">
                {{ factor }}
              </li>
            </ul>
          </div>

          <div class="sb-glossary-term__section">
            <h4 class="sb-glossary-term__subhead">How to interpret &amp; relevance</h4>
            <ul class="sb-glossary-term__bands">
              <li v-for="band in entry.interpretationBands" :key="band.range" class="sb-band-row">
                <div class="sb-band-row__head">
                  <span class="font-telemetry sb-band-row__range">{{ band.range }}</span>
                  <BaseBadge :tone="band.tone" dot>{{ band.label }}</BaseBadge>
                </div>
                <p class="sb-band-row__meaning">{{ band.meaning }}</p>
              </li>
            </ul>
          </div>
        </div>
      </div>

      <template v-if="relatedEntries.length > 0" #footer>
        <div class="sb-glossary-term__related">
          <span class="sb-glossary-term__related-label">Related terms:</span>
          <div class="sb-glossary-term__related-chips">
            <button
              v-for="rel in relatedEntries"
              :key="rel.id"
              type="button"
              class="sb-glossary-term__chip"
              @click="emit('selectRelated', rel.id)"
            >
              <span class="font-telemetry">{{ rel.shortLabel }}</span>
              <span class="sb-glossary-term__chip-sub">{{ rel.fullName }}</span>
            </button>
          </div>
        </div>
      </template>
    </BaseCard>
  </article>
</template>

<style scoped>
.sb-glossary-term {
  scroll-margin-top: calc(var(--topbar-height) + var(--space-4));
  border-radius: var(--radius-lg);
  transition: box-shadow var(--duration-normal) var(--ease-standard);
}

.sb-glossary-term--highlighted {
  box-shadow:
    0 0 0 2px var(--brand-primary),
    var(--shadow-md);
}

.sb-glossary-term:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 3px;
}

.sb-glossary-term__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2) var(--space-3);
  width: 100%;
}

.sb-glossary-term__title-wrap {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2-5);
  min-width: 0;
  margin: 0;
}

.sb-glossary-term__code {
  display: inline-flex;
  align-items: center;
  padding: 3px 10px;
  border-radius: var(--radius-sm);
  background-color: var(--brand-soft);
  color: var(--brand-text);
  font-size: var(--text-body-sm);
  font-weight: 700;
  letter-spacing: 0.02em;
}

.sb-glossary-term__title {
  font-family: var(--font-display);
  font-size: var(--text-h3);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-glossary-term__meta {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  flex-shrink: 0;
}

.sb-glossary-term__unit {
  font-size: var(--text-caption);
  color: var(--text-muted);
}

.sb-glossary-term__body {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-glossary-term__section {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-glossary-term__subhead {
  font-family: var(--font-body);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-glossary-term__para {
  margin: 0;
  font-size: var(--text-body);
  line-height: 1.6;
  color: var(--text-primary);
}

.sb-glossary-term__formula {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  padding: var(--space-3) var(--space-3-5);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-glossary-term__formula-label {
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.sb-glossary-term__formula-code {
  font-size: var(--text-code);
  color: var(--text-primary);
  overflow-wrap: anywhere;
}

.sb-glossary-term__columns {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--space-5);
}

@media (min-width: 900px) {
  .sb-glossary-term__columns {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
    gap: var(--space-6);
  }
}

.sb-glossary-term__list {
  margin: 0;
  padding-left: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-glossary-term__bands {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.sb-band-row {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  padding: var(--space-2-5) var(--space-3);
  border-radius: var(--radius-md);
  background-color: var(--bg-subtle);
  border: 1px solid var(--border-hairline);
}

.sb-band-row__head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.sb-band-row__range {
  font-size: var(--text-mono-table);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-band-row__meaning {
  margin: 0;
  font-size: var(--text-caption);
  line-height: 1.45;
  color: var(--text-secondary);
}

.sb-glossary-term__related {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
}

.sb-glossary-term__related-label {
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--text-muted);
}

.sb-glossary-term__related-chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1-5);
}

.sb-glossary-term__chip {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  min-height: 30px;
  padding: 2px var(--space-2-5);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-strong);
  background-color: var(--bg-surface);
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: var(--text-caption);
  font-weight: 600;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-glossary-term__chip:hover {
  border-color: var(--brand-primary);
  background-color: var(--brand-soft);
  color: var(--brand-text);
}

.sb-glossary-term__chip-sub {
  display: none;
  font-weight: 400;
  color: var(--text-muted);
}

@media (min-width: 640px) {
  .sb-glossary-term__chip-sub {
    display: inline;
  }
}

@media (pointer: coarse) {
  .sb-glossary-term__chip {
    min-height: var(--space-11);
    padding: 0 var(--space-3);
  }
}
</style>
