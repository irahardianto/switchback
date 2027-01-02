import { z } from 'zod';
import rawGlossaryEntries from './entries.json';
import type { GlossaryCategoryMeta, GlossaryEntry, GlossaryTermId } from './types';

const GlossaryTermIdSchema = z.enum([
  'acwr',
  'ctl',
  'atl',
  'tsb',
  'tss',
  'hrv',
  'rhr',
  'sleep-debt',
  'body-battery',
  'daily-stress',
  'spo2',
  'readiness-score',
  'vo2-max',
  'vdot',
  'ftp',
  'css',
  'np',
  'hr-zones',
  'aerobic-te',
]);

const GlossaryBandSchema = z.object({
  range: z.string(),
  label: z.string(),
  meaning: z.string(),
  tone: z.enum(['ready', 'caution', 'rest', 'info', 'neutral']),
});

const GlossaryEntrySchema = z.object({
  id: GlossaryTermIdSchema,
  shortLabel: z.string(),
  fullName: z.string(),
  category: z.enum(['training-load', 'physiology', 'performance']),
  unit: z.string().optional(),
  aliases: z.array(z.string()),
  briefSummary: z.string(),
  briefImpacts: z.string(),
  briefRelevance: z.string(),
  detailedExplanation: z.array(z.string()),
  impactFactors: z.array(z.string()),
  interpretationBands: z.array(GlossaryBandSchema),
  formulaNote: z.string().optional(),
  relatedIds: z.array(GlossaryTermIdSchema),
});

const GlossaryRecordSchema = z.record(GlossaryTermIdSchema, GlossaryEntrySchema);

/** Ordered list of glossary categories used for filtering and grouping. */
export const GLOSSARY_CATEGORIES: readonly GlossaryCategoryMeta[] = [
  {
    id: 'training-load',
    label: 'Training Load & Form',
    description:
      'Workload balance, fitness accumulation, fatigue decay, and daily stress budgeting.',
  },
  {
    id: 'physiology',
    label: 'Recovery & Physiology',
    description:
      'Autonomic baselines, sleep balance, energy reserves, and daily readiness signals.',
  },
  {
    id: 'performance',
    label: 'Benchmarks & Zones',
    description: 'Aerobic capacity, threshold benchmarks, power metrics, and intensity zones.',
  },
] as const;

const GLOSSARY_RECORD = GlossaryRecordSchema.parse(rawGlossaryEntries);

/** Authoritative sports-science glossary entries used across popovers and the Glossary page. */
export const GLOSSARY_ENTRIES: readonly GlossaryEntry[] = Object.values(GLOSSARY_RECORD);

/** O(1) lookup map from GlossaryTermId to its full GlossaryEntry. */
export const GLOSSARY_MAP: ReadonlyMap<GlossaryTermId, GlossaryEntry> = new Map(
  GLOSSARY_ENTRIES.map((entry) => [entry.id, entry]),
);
