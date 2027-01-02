import { GLOSSARY_CATEGORIES, GLOSSARY_ENTRIES, GLOSSARY_MAP } from './data';
import type {
  GlossaryCategoryId,
  GlossaryCategoryMeta,
  GlossaryEntry,
  GlossaryTermId,
} from './types';

const MAX_TERM_CANDIDATE_LENGTH = 64;
const MAX_SEARCH_QUERY_LENGTH = 200;
const MAX_SEARCH_TOKENS = 16;

/** Grouped glossary entries paired with their category metadata. */
export interface GlossaryCategoryGroup {
  readonly category: GlossaryCategoryMeta;
  readonly entries: readonly GlossaryEntry[];
}

function buildSearchHaystack(entry: GlossaryEntry): string {
  return [
    entry.id,
    entry.shortLabel,
    entry.fullName,
    entry.unit ?? '',
    entry.formulaNote ?? '',
    ...entry.aliases,
    entry.briefSummary,
    entry.briefImpacts,
    entry.briefRelevance,
    ...entry.detailedExplanation,
    ...entry.impactFactors,
    ...entry.interpretationBands.flatMap((band) => [band.range, band.label, band.meaning]),
  ]
    .join(' ')
    .toLowerCase();
}

const PRECOMPUTED_HAYSTACKS: ReadonlyMap<GlossaryEntry, string> = new Map(
  GLOSSARY_ENTRIES.map((entry) => [entry, buildSearchHaystack(entry)]),
);

/**
 * Type guard verifying whether an arbitrary string matches a known GlossaryTermId.
 *
 * @param value - Candidate identifier (e.g., from URL hash or query param)
 * @returns True if value exists in the glossary catalog
 */
export function isGlossaryTermId(value: string): value is GlossaryTermId {
  return value.length <= MAX_TERM_CANDIDATE_LENGTH && GLOSSARY_MAP.has(value as GlossaryTermId);
}

/**
 * Safely looks up a glossary entry by an arbitrary string ID without throwing.
 *
 * @param id - Candidate glossary term identifier
 * @returns Matching GlossaryEntry, or undefined when not found
 */
export function findGlossaryTerm(id: string): GlossaryEntry | undefined {
  if (!isGlossaryTermId(id)) {
    return undefined;
  }
  return GLOSSARY_MAP.get(id);
}

/**
 * Retrieves a glossary entry by its canonical ID.
 *
 * @param id - Canonical glossary term identifier
 * @returns Matching GlossaryEntry
 * @throws {Error} when id does not match any registered glossary term
 */
export function getGlossaryTerm(id: GlossaryTermId): GlossaryEntry {
  const entry = GLOSSARY_MAP.get(id);
  if (!entry) {
    throw new Error(`Unknown glossary term: ${id}`);
  }
  return entry;
}

/**
 * Resolves a deep-link term identifier from a route hash (e.g. "#atl") or query value (e.g. "atl").
 *
 * @param hash - Raw location hash (with or without leading "#")
 * @param queryTerm - Optional query parameter value
 * @returns Validated GlossaryTermId or null when neither matches a known term
 */
export function resolveGlossaryTermFromRoute(
  hash: string,
  queryTerm?: string | null,
): GlossaryTermId | null {
  const trimmedHash = hash.replace(/^#/, '').trim();
  if (trimmedHash.length > 0 && trimmedHash.length <= MAX_TERM_CANDIDATE_LENGTH) {
    const normalizedHash = trimmedHash.toLowerCase();
    if (isGlossaryTermId(normalizedHash)) {
      return normalizedHash;
    }
  }

  const trimmedQuery = (queryTerm ?? '').trim();
  if (trimmedQuery.length > 0 && trimmedQuery.length <= MAX_TERM_CANDIDATE_LENGTH) {
    const normalizedQuery = trimmedQuery.toLowerCase();
    if (isGlossaryTermId(normalizedQuery)) {
      return normalizedQuery;
    }
  }

  return null;
}

/**
 * Pure filter matching glossary entries by optional category and free-text query across
 * abbreviations, full names, aliases, summaries, impact factors, formulas, interpretation bands,
 * and explanations. Bounds query length and token count to stay responsive on large pastes.
 *
 * @param query - User search text
 * @param category - Active category filter, or 'all'
 * @param entries - Source glossary catalog (defaults to GLOSSARY_ENTRIES)
 * @returns Filtered list of matching GlossaryEntry records
 */
export function filterGlossaryTerms(
  query: string,
  category: GlossaryCategoryId | 'all',
  entries: readonly GlossaryEntry[] = GLOSSARY_ENTRIES,
): readonly GlossaryEntry[] {
  const normalized = query.slice(0, MAX_SEARCH_QUERY_LENGTH).trim().toLowerCase();
  const tokens = normalized
    ? Array.from(new Set(normalized.split(/\s+/).filter(Boolean))).slice(0, MAX_SEARCH_TOKENS)
    : [];

  return entries.filter((entry) => {
    if (category !== 'all' && entry.category !== category) {
      return false;
    }
    if (tokens.length === 0) {
      return true;
    }

    const haystack = PRECOMPUTED_HAYSTACKS.get(entry) ?? buildSearchHaystack(entry);
    return tokens.every((token) => haystack.includes(token));
  });
}

/**
 * Groups glossary entries into display order matching GLOSSARY_CATEGORIES, omitting empty groups.
 *
 * @param entries - Entries to group
 * @returns Non-empty category groups in canonical display order
 */
export function groupGlossaryTermsByCategory(
  entries: readonly GlossaryEntry[],
): readonly GlossaryCategoryGroup[] {
  const byCategory = new Map<GlossaryCategoryId, GlossaryEntry[]>();
  for (const entry of entries) {
    const bucket = byCategory.get(entry.category);
    if (bucket) {
      bucket.push(entry);
    } else {
      byCategory.set(entry.category, [entry]);
    }
  }

  const groups: GlossaryCategoryGroup[] = [];
  for (const cat of GLOSSARY_CATEGORIES) {
    const matched = byCategory.get(cat.id);
    if (matched && matched.length > 0) {
      groups.push({ category: cat, entries: matched });
    }
  }
  return groups;
}
