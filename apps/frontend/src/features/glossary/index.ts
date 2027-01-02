export { GLOSSARY_CATEGORIES, GLOSSARY_ENTRIES, GLOSSARY_MAP } from './data';
export {
  filterGlossaryTerms,
  findGlossaryTerm,
  getGlossaryTerm,
  groupGlossaryTermsByCategory,
  isGlossaryTermId,
  resolveGlossaryTermFromRoute,
} from './search';
export type { GlossaryCategoryGroup } from './search';
export { activeTermPopoverId, closeAllTermPopovers, createTermPopoverId } from './popoverState';
export { default as TermInfoPopover } from './components/TermInfoPopover.vue';
export { default as GlossaryTermCard } from './components/GlossaryTermCard.vue';
export type {
  GlossaryBandTone,
  GlossaryCategoryId,
  GlossaryCategoryMeta,
  GlossaryEntry,
  GlossaryInterpretationBand,
  GlossaryTermId,
} from './types';
