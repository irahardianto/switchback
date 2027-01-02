/** Logical grouping categories for sports-science and telemetry glossary terms. */
export type GlossaryCategoryId = 'training-load' | 'physiology' | 'performance';

/** Canonical identifiers for every term documented in the Switchback glossary. */
export type GlossaryTermId =
  | 'acwr'
  | 'ctl'
  | 'atl'
  | 'tsb'
  | 'tss'
  | 'hrv'
  | 'rhr'
  | 'sleep-debt'
  | 'body-battery'
  | 'daily-stress'
  | 'spo2'
  | 'readiness-score'
  | 'vo2-max'
  | 'vdot'
  | 'ftp'
  | 'css'
  | 'np'
  | 'hr-zones'
  | 'aerobic-te';

/** Semantic visual tone for an interpretation band on a glossary card. */
export type GlossaryBandTone = 'ready' | 'caution' | 'rest' | 'info' | 'neutral';

/** Metadata describing a glossary category filter pill and section header. */
export interface GlossaryCategoryMeta {
  readonly id: GlossaryCategoryId;
  readonly label: string;
  readonly description: string;
}

/** A single reference range / threshold band showing how to interpret a metric. */
export interface GlossaryInterpretationBand {
  readonly range: string;
  readonly label: string;
  readonly meaning: string;
  readonly tone: GlossaryBandTone;
}

/** Complete glossary definition powering both brief info popovers and detailed glossary cards. */
export interface GlossaryEntry {
  readonly id: GlossaryTermId;
  readonly shortLabel: string;
  readonly fullName: string;
  readonly category: GlossaryCategoryId;
  readonly unit?: string | undefined;
  readonly aliases: readonly string[];
  /** Concise 1–2 sentence explanation shown inside the hover/tap info popover. */
  readonly briefSummary: string;
  /** Concise summary of factors that move this metric up or down (shown in popover). */
  readonly briefImpacts: string;
  /** Concise relevance / target guidance (shown in popover). */
  readonly briefRelevance: string;
  /** Expanded multi-paragraph explanation shown on the full Glossary page. */
  readonly detailedExplanation: readonly string[];
  /** Structured list of concrete factors that impact this metric. */
  readonly impactFactors: readonly string[];
  /** Actionable interpretation bands or target thresholds. */
  readonly interpretationBands: readonly GlossaryInterpretationBand[];
  /** Optional mathematical formula or model note for quantitative metrics. */
  readonly formulaNote?: string | undefined;
  /** Related glossary terms for cross-navigation. */
  readonly relatedIds: readonly GlossaryTermId[];
}
