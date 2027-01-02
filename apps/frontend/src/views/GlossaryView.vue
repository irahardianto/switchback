<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { BookOpen, Search, X } from 'lucide-vue-next';
import { AppShell } from '@/components/layout';
import { BaseButton, BaseCard, BaseEmptyState } from '@/components/ui';
import {
  GLOSSARY_CATEGORIES,
  GLOSSARY_ENTRIES,
  GlossaryTermCard,
  filterGlossaryTerms,
  groupGlossaryTermsByCategory,
  resolveGlossaryTermFromRoute,
} from '@/features/glossary';
import type { GlossaryCategoryId, GlossaryTermId } from '@/features/glossary';

const MAX_SEARCH_LENGTH = 120;

const route = useRoute();
const router = useRouter();

const searchQuery = ref('');
const activeCategory = ref<GlossaryCategoryId | 'all'>('all');
const highlightedTermId = ref<GlossaryTermId | null>(null);

const filteredEntries = computed(() =>
  filterGlossaryTerms(searchQuery.value, activeCategory.value),
);

const groupedEntries = computed(() => groupGlossaryTermsByCategory(filteredEntries.value));

const categoryCounts = computed<Readonly<Record<GlossaryCategoryId | 'all', number>>>(() => {
  const counts = Object.fromEntries([
    ['all', GLOSSARY_ENTRIES.length],
    ...GLOSSARY_CATEGORIES.map((cat) => [cat.id, 0]),
  ]) as Record<GlossaryCategoryId | 'all', number>;

  for (const entry of GLOSSARY_ENTRIES) {
    counts[entry.category] += 1;
  }
  return counts;
});

function prefersReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

async function focusTerm(termId: GlossaryTermId, smooth = false): Promise<void> {
  // Clear active filters if the deep-linked term would otherwise be hidden.
  if (
    activeCategory.value !== 'all' &&
    !filteredEntries.value.some((entry) => entry.id === termId)
  ) {
    activeCategory.value = 'all';
  }
  if (searchQuery.value.trim() && !filteredEntries.value.some((entry) => entry.id === termId)) {
    searchQuery.value = '';
  }

  highlightedTermId.value = termId;
  await nextTick();

  const target = document.getElementById(termId);
  if (target) {
    if (typeof target.scrollIntoView === 'function') {
      const behavior = smooth && !prefersReducedMotion() ? 'smooth' : 'auto';
      target.scrollIntoView({ behavior, block: 'start' });
    }
    target.focus({ preventScroll: true });
  }
}

async function handleJumpToTerm(termId: GlossaryTermId): Promise<void> {
  if (route.hash !== `#${termId}`) {
    await router.push({ path: '/glossary', hash: `#${termId}` });
    return;
  }
  await focusTerm(termId, true);
}

function clearFilters(): void {
  searchQuery.value = '';
  activeCategory.value = 'all';
}

function readRouteTerm(): GlossaryTermId | null {
  const rawTerm = route.query['term'];
  const queryTerm = Array.isArray(rawTerm) ? rawTerm[0] : rawTerm;
  return resolveGlossaryTermFromRoute(route.hash, queryTerm);
}

onMounted(async () => {
  const initialTerm = readRouteTerm();
  if (initialTerm) {
    await focusTerm(initialTerm, false);
  }
});

watch(
  () => [route.hash, route.query['term']] as const,
  async () => {
    const resolved = readRouteTerm();
    if (resolved) {
      await focusTerm(resolved, true);
    }
  },
);
</script>

<template>
  <AppShell title="Glossary">
    <div class="sb-glossary">
      <header class="sb-glossary__header">
        <div class="sb-glossary__title-wrap">
          <div class="sb-glossary__eyebrow">
            <BookOpen :size="14" aria-hidden="true" />
            <span>Sports Science Reference</span>
          </div>
          <h1 class="sb-glossary__h1">Training Glossary</h1>
          <p class="sb-glossary__subtitle prose-measure">
            Clear definitions, physiological drivers, and interpretation bands for every workload,
            recovery, and performance metric across Switchback.
          </p>
        </div>

        <div class="font-telemetry sb-glossary__count-badge" aria-live="polite">
          {{ filteredEntries.length }} of {{ GLOSSARY_ENTRIES.length }} terms
        </div>
      </header>

      <BaseCard padding="sm" class="sb-glossary__toolbar-card">
        <div class="sb-glossary__controls">
          <div class="sb-glossary__search-wrap">
            <label for="glossary-search" class="sb-glossary__sr-only">
              Search glossary terms
            </label>
            <Search :size="16" class="sb-glossary__search-icon" aria-hidden="true" />
            <input
              id="glossary-search"
              v-model="searchQuery"
              type="search"
              :maxlength="MAX_SEARCH_LENGTH"
              class="sb-glossary__search-input"
              placeholder="Search terms, abbreviations, or concepts (e.g. ATL, ACWR, fatigue, Zone 2)…"
              autocomplete="off"
            />
            <button
              v-if="searchQuery"
              type="button"
              class="sb-glossary__search-clear"
              aria-label="Clear search"
              @click="searchQuery = ''"
            >
              <X :size="14" aria-hidden="true" />
            </button>
          </div>

          <div class="sb-glossary__cats" role="group" aria-label="Filter glossary by category">
            <button
              type="button"
              :aria-pressed="activeCategory === 'all'"
              :class="[
                'sb-glossary__cat-btn',
                { 'sb-glossary__cat-btn--active': activeCategory === 'all' },
              ]"
              @click="activeCategory = 'all'"
            >
              <span>All</span>
              <span class="font-telemetry sb-glossary__cat-count">{{ categoryCounts.all }}</span>
            </button>

            <button
              v-for="cat in GLOSSARY_CATEGORIES"
              :key="cat.id"
              type="button"
              :aria-pressed="activeCategory === cat.id"
              :class="[
                'sb-glossary__cat-btn',
                { 'sb-glossary__cat-btn--active': activeCategory === cat.id },
              ]"
              @click="activeCategory = cat.id"
            >
              <span>{{ cat.label }}</span>
              <span class="font-telemetry sb-glossary__cat-count">
                {{ categoryCounts[cat.id] }}
              </span>
            </button>
          </div>

          <nav
            v-if="filteredEntries.length > 0"
            class="sb-glossary__index"
            aria-label="Jump to term"
          >
            <button
              v-for="entry in filteredEntries"
              :key="entry.id"
              type="button"
              :aria-current="highlightedTermId === entry.id ? 'location' : undefined"
              :class="[
                'font-telemetry sb-glossary__jump-pill',
                { 'sb-glossary__jump-pill--active': highlightedTermId === entry.id },
              ]"
              @click="handleJumpToTerm(entry.id)"
            >
              {{ entry.shortLabel }}
            </button>
          </nav>
        </div>
      </BaseCard>

      <BaseCard v-if="groupedEntries.length === 0">
        <BaseEmptyState
          title="No matching glossary terms"
          description="Try searching by abbreviation (ACWR, ATL, CTL, TSB, HRV) or clear your category filter."
        >
          <template #action>
            <BaseButton variant="secondary" @click="clearFilters">Reset filters</BaseButton>
          </template>
        </BaseEmptyState>
      </BaseCard>

      <div v-else class="sb-glossary__groups">
        <section
          v-for="group in groupedEntries"
          :key="group.category.id"
          class="sb-glossary__group"
          :aria-labelledby="`glossary-cat-${group.category.id}`"
        >
          <div class="sb-glossary__group-head">
            <h2 :id="`glossary-cat-${group.category.id}`" class="sb-glossary__group-title">
              {{ group.category.label }}
            </h2>
            <p class="sb-glossary__group-desc">{{ group.category.description }}</p>
          </div>

          <div class="sb-glossary__cards">
            <GlossaryTermCard
              v-for="entry in group.entries"
              :key="entry.id"
              :entry="entry"
              :highlighted="highlightedTermId === entry.id"
              @select-related="handleJumpToTerm"
            />
          </div>
        </section>
      </div>
    </div>
  </AppShell>
</template>

<style scoped>
.sb-glossary {
  display: flex;
  flex-direction: column;
  gap: var(--space-6);
}

.sb-glossary__header {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  justify-content: space-between;
  gap: var(--space-4);
}

.sb-glossary__title-wrap {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
}

.sb-glossary__eyebrow {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  font-size: var(--text-label-caps);
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--brand-text);
}

.sb-glossary__h1 {
  font-family: var(--font-display);
  font-size: var(--text-h1);
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.sb-glossary__subtitle {
  margin: 0;
  font-size: var(--text-body-sm);
  line-height: 1.5;
  color: var(--text-secondary);
}

.sb-glossary__count-badge {
  display: inline-flex;
  align-items: center;
  padding: var(--space-1-5) var(--space-3);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-hairline);
  background-color: var(--bg-surface);
  font-size: var(--text-caption);
  font-weight: 600;
  color: var(--text-secondary);
}

.sb-glossary__controls {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.sb-glossary__sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

.sb-glossary__search-wrap {
  position: relative;
  display: flex;
  align-items: center;
}

.sb-glossary__search-icon {
  position: absolute;
  left: var(--space-3);
  color: var(--text-muted);
  pointer-events: none;
}

.sb-glossary__search-input {
  width: 100%;
  min-height: 44px;
  padding: var(--space-2) var(--space-11) var(--space-2) var(--space-10);
  border: 1px solid var(--border-control);
  border-radius: var(--radius-md);
  background-color: var(--bg-surface);
  color: var(--text-primary);
  font-family: var(--font-body);
  font-size: 1rem;
  transition: var(--transition-colors);
}

.sb-glossary__search-input::-webkit-search-cancel-button {
  -webkit-appearance: none;
  appearance: none;
}

.sb-glossary__search-input::placeholder {
  color: var(--text-muted);
}

.sb-glossary__search-input:focus {
  outline: 2px solid transparent;
  border-color: var(--border-focus);
  box-shadow: 0 0 0 3px var(--focus-ring-soft);
}

.sb-glossary__search-clear {
  position: absolute;
  right: var(--space-1-5);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border: 0;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}

.sb-glossary__search-clear:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-glossary__cats {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
}

.sb-glossary__cat-btn {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1-5);
  min-height: 36px;
  padding: 0 var(--space-3);
  border-radius: var(--radius-md);
  border: 1px solid var(--border-strong);
  background-color: var(--bg-subtle);
  color: var(--text-secondary);
  font-family: var(--font-body);
  font-size: var(--text-body-sm);
  font-weight: 500;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-glossary__cat-btn:hover {
  background-color: var(--bg-hover);
  color: var(--text-primary);
}

.sb-glossary__cat-btn--active {
  background-color: var(--brand-soft);
  border-color: var(--brand-primary);
  color: var(--brand-text);
  font-weight: 600;
}

.sb-glossary__cat-count {
  font-size: 0.6875rem;
  opacity: 0.85;
}

.sb-glossary__index {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1-5);
  padding-top: var(--space-2-5);
  border-top: 1px solid var(--border-hairline);
}

.sb-glossary__jump-pill {
  display: inline-flex;
  align-items: center;
  min-height: 30px;
  padding: 2px var(--space-2-5);
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-strong);
  background-color: var(--bg-surface);
  color: var(--text-secondary);
  font-size: var(--text-caption);
  font-weight: 600;
  cursor: pointer;
  transition: var(--transition-colors);
}

.sb-glossary__jump-pill:hover {
  border-color: var(--brand-primary);
  color: var(--brand-text);
  background-color: var(--brand-soft);
}

.sb-glossary__jump-pill--active {
  border-color: var(--brand-primary);
  background-color: var(--brand-primary);
  color: var(--text-on-brand);
}

.sb-glossary__groups {
  display: flex;
  flex-direction: column;
  gap: var(--space-8);
}

.sb-glossary__group {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.sb-glossary__group-head {
  display: flex;
  flex-direction: column;
  gap: var(--space-0-5);
  padding-bottom: var(--space-2);
  border-bottom: 1px solid var(--border-hairline);
}

.sb-glossary__group-title {
  font-family: var(--font-display);
  font-size: var(--text-h2);
  font-weight: 600;
  color: var(--text-primary);
}

.sb-glossary__group-desc {
  margin: 0;
  font-size: var(--text-body-sm);
  color: var(--text-secondary);
}

.sb-glossary__cards {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

@media (min-width: 768px) {
  .sb-glossary__search-input {
    font-size: var(--text-body-sm);
  }
}

@media (pointer: coarse) {
  .sb-glossary__search-clear {
    right: 0;
    min-width: var(--space-11);
    min-height: var(--space-11);
  }

  .sb-glossary__cat-btn {
    min-height: var(--space-11);
  }

  .sb-glossary__jump-pill {
    min-height: var(--space-11);
    padding: 0 var(--space-3);
  }
}
</style>
