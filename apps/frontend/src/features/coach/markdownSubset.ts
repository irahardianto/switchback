/** Inline text token produced by `parseMarkdownSubset`. */
export type MarkdownInline =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'strong'; readonly text: string }
  | { readonly kind: 'em'; readonly text: string }
  | { readonly kind: 'code'; readonly text: string };

/** Block-level node produced by `parseMarkdownSubset`. */
export type MarkdownBlock =
  | {
      readonly kind: 'heading';
      readonly level: 1 | 2 | 3;
      readonly inlines: readonly MarkdownInline[];
    }
  | { readonly kind: 'unordered-list'; readonly items: readonly (readonly MarkdownInline[])[] }
  | { readonly kind: 'ordered-list'; readonly items: readonly (readonly MarkdownInline[])[] }
  | { readonly kind: 'paragraph'; readonly lines: readonly (readonly MarkdownInline[])[] };

const INLINE_PATTERN = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*)/g;

function toInlineToken(raw: string): MarkdownInline {
  if (raw.startsWith('`') && raw.endsWith('`') && raw.length >= 2) {
    return { kind: 'code', text: raw.slice(1, -1) };
  }
  if (raw.startsWith('**') && raw.endsWith('**') && raw.length >= 4) {
    return { kind: 'strong', text: raw.slice(2, -2) };
  }
  if (raw.startsWith('*') && raw.endsWith('*') && raw.length >= 2) {
    return { kind: 'em', text: raw.slice(1, -1) };
  }
  return { kind: 'text', text: raw };
}

/**
 * Tokenizes a single line of text into safe inline spans (`strong`, `em`, `code`, `text`).
 * Raw HTML tags or markdown links remain literal text nodes so Vue interpolates them safely.
 */
export function parseInlineMarkdown(line: string): MarkdownInline[] {
  if (!line) {
    return [];
  }

  const tokens: MarkdownInline[] = [];
  let cursor = 0;

  for (const match of line.matchAll(INLINE_PATTERN)) {
    const idx = match.index;
    const raw = match[0];
    if (idx > cursor) {
      tokens.push({ kind: 'text', text: line.slice(cursor, idx) });
    }
    tokens.push(toInlineToken(raw));
    cursor = idx + raw.length;
  }

  if (cursor < line.length) {
    tokens.push({ kind: 'text', text: line.slice(cursor) });
  }

  return tokens;
}

class MarkdownBlockAccumulator {
  readonly blocks: MarkdownBlock[] = [];
  private paragraphLines: (readonly MarkdownInline[])[] = [];
  private listKind: 'unordered-list' | 'ordered-list' | null = null;
  private listItems: (readonly MarkdownInline[])[] = [];

  flushParagraph(): void {
    if (this.paragraphLines.length > 0) {
      this.blocks.push({ kind: 'paragraph', lines: this.paragraphLines });
      this.paragraphLines = [];
    }
  }

  flushList(): void {
    if (this.listKind !== null && this.listItems.length > 0) {
      this.blocks.push({ kind: this.listKind, items: this.listItems });
      this.listKind = null;
      this.listItems = [];
    }
  }

  pushListItem(kind: 'unordered-list' | 'ordered-list', text: string): void {
    this.flushParagraph();
    if (this.listKind !== kind) {
      this.flushList();
      this.listKind = kind;
    }
    this.listItems.push(parseInlineMarkdown(text));
  }

  processLine(rawLine: string): void {
    const trimmed = rawLine.trim();
    if (!trimmed) {
      this.flushParagraph();
      this.flushList();
      return;
    }
    const headingMatch = /^(#{1,3})\s+(.+)$/.exec(trimmed);
    if (headingMatch?.[1] && headingMatch[2]) {
      this.flushParagraph();
      this.flushList();
      const rawLevel = headingMatch[1].length;
      const level: 1 | 2 | 3 = rawLevel === 1 ? 1 : rawLevel === 2 ? 2 : 3;
      this.blocks.push({ kind: 'heading', level, inlines: parseInlineMarkdown(headingMatch[2]) });
      return;
    }
    const ulMatch = /^[-*]\s+(.+)$/.exec(trimmed);
    if (ulMatch?.[1]) {
      this.pushListItem('unordered-list', ulMatch[1]);
      return;
    }
    const olMatch = /^\d+\.\s+(.+)$/.exec(trimmed);
    if (olMatch?.[1]) {
      this.pushListItem('ordered-list', olMatch[1]);
      return;
    }
    this.flushList();
    this.paragraphLines.push(parseInlineMarkdown(trimmed));
  }

  finalize(): MarkdownBlock[] {
    this.flushParagraph();
    this.flushList();
    return this.blocks;
  }
}

/**
 * Parses a safe subset of Markdown (headings, bullet/numbered lists, paragraphs, inline bold/italic/code)
 * into structured AST blocks for declarative Vue template rendering without `v-html`.
 */
export function parseMarkdownSubset(source: string): MarkdownBlock[] {
  const normalized = source.replace(/\r\n?/g, '\n').trim();
  if (!normalized) {
    return [];
  }
  const accumulator = new MarkdownBlockAccumulator();
  for (const rawLine of normalized.split('\n')) {
    accumulator.processLine(rawLine);
  }
  return accumulator.finalize();
}
