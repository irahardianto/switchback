import { describe, expect, it } from 'vitest';
import { GLOSSARY_CATEGORIES, GLOSSARY_ENTRIES } from './data';
import {
  filterGlossaryTerms,
  findGlossaryTerm,
  getGlossaryTerm,
  groupGlossaryTermsByCategory,
  isGlossaryTermId,
  resolveGlossaryTermFromRoute,
} from './search';

describe('glossary pure logic', () => {
  it('should expose valid unique entries with valid relatedIds across the catalog', () => {
    const ids = new Set(GLOSSARY_ENTRIES.map((e) => e.id));
    expect(ids.size).toBe(GLOSSARY_ENTRIES.length);
    expect(GLOSSARY_ENTRIES.length).toBeGreaterThanOrEqual(15);

    for (const entry of GLOSSARY_ENTRIES) {
      expect(entry.briefSummary.length).toBeGreaterThan(20);
      expect(entry.briefImpacts.length).toBeGreaterThan(10);
      expect(entry.briefRelevance.length).toBeGreaterThan(10);
      expect(entry.detailedExplanation.length).toBeGreaterThanOrEqual(2);
      expect(entry.impactFactors.length).toBeGreaterThanOrEqual(3);
      expect(entry.interpretationBands.length).toBeGreaterThanOrEqual(3);

      for (const rel of entry.relatedIds) {
        expect(ids.has(rel)).toBe(true);
        expect(rel).not.toBe(entry.id);
      }
    }
  });

  it('should validate known and unknown glossary term IDs and support safe vs throwing lookup', () => {
    expect(isGlossaryTermId('acwr')).toBe(true);
    expect(isGlossaryTermId('atl')).toBe(true);
    expect(isGlossaryTermId('ctl')).toBe(true);
    expect(isGlossaryTermId('tsb')).toBe(true);
    expect(isGlossaryTermId('unknown-term')).toBe(false);
    expect(getGlossaryTerm('atl').shortLabel).toBe('ATL');
    expect(findGlossaryTerm('atl')?.shortLabel).toBe('ATL');
    expect(findGlossaryTerm('unknown-term')).toBeUndefined();
    expect(() => getGlossaryTerm('unknown-term' as never)).toThrow(/Unknown glossary term/);
  });

  it('should resolve deep-link term from hash or query parameter safely with length bounds', () => {
    expect(resolveGlossaryTermFromRoute('#atl')).toBe('atl');
    expect(resolveGlossaryTermFromRoute('#ACWR')).toBe('acwr');
    expect(resolveGlossaryTermFromRoute('', 'tsb')).toBe('tsb');
    expect(resolveGlossaryTermFromRoute('#invalid', 'ctl')).toBe('ctl');
    expect(resolveGlossaryTermFromRoute('#nope', 'also-nope')).toBeNull();
    expect(resolveGlossaryTermFromRoute(`#${'a'.repeat(500)}`)).toBeNull();
  });

  it('should filter glossary terms across aliases, formulas, interpretation bands, and bounded queries', () => {
    const loadTerms = filterGlossaryTerms('', 'training-load');
    expect(loadTerms.every((t) => t.category === 'training-load')).toBe(true);
    expect(loadTerms.map((t) => t.id)).toEqual(
      expect.arrayContaining(['acwr', 'ctl', 'atl', 'tsb', 'tss']),
    );

    const fatigueSearch = filterGlossaryTerms('acute fatigue', 'all');
    expect(fatigueSearch.some((t) => t.id === 'atl')).toBe(true);

    const aliasSearch = filterGlossaryTerms('rmssd', 'all');
    expect(aliasSearch.map((t) => t.id)).toEqual(['hrv']);

    const bandSearch = filterGlossaryTerms('underload', 'all');
    expect(bandSearch.some((t) => t.id === 'acwr')).toBe(true);

    const formulaSearch = filterGlossaryTerms('ctl - atl', 'all');
    expect(formulaSearch.some((t) => t.id === 'tsb')).toBe(true);

    const oversizedQuery = filterGlossaryTerms('acwr '.repeat(200), 'all');
    expect(oversizedQuery.some((t) => t.id === 'acwr')).toBe(true);

    const emptySearch = filterGlossaryTerms('nonexistentxyz123', 'all');
    expect(emptySearch).toHaveLength(0);
  });

  it('should group glossary terms in canonical category order and omit empty categories', () => {
    const allGroups = groupGlossaryTermsByCategory(GLOSSARY_ENTRIES);
    expect(allGroups.map((g) => g.category.id)).toEqual(GLOSSARY_CATEGORIES.map((c) => c.id));

    const singleGroup = groupGlossaryTermsByCategory(filterGlossaryTerms('vdot', 'all'));
    expect(singleGroup).toHaveLength(1);
    expect(singleGroup[0]?.category.id).toBe('performance');

    expect(groupGlossaryTermsByCategory([])).toEqual([]);
  });
});
