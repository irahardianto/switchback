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

    if (raw.startsWith('`') && raw.endsWith('`') && raw.length >= 2) {
      tokens.push({ kind: 'code', text: raw.slice(1, -1) });
    } else if (raw.startsWith('**') && raw.endsWith('**') && raw.length >= 4) {
      tokens.push({ kind: 'strong', text: raw.slice(2, -2) });
    } else if (raw.startsWith('*') && raw.endsWith('*') && raw.length >= 2) {
      tokens.push({ kind: 'em', text: raw.slice(1, -1) });
    } else {
      tokens.push({ kind: 'text', text: raw });
    }

    cursor = idx + raw.length;
  }

  if (cursor < line.length) {
    tokens.push({ kind: 'text', text: line.slice(cursor) });
  }

  return tokens;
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

  const rawLines = normalized.split('\n');
  const blocks: MarkdownBlock[] = [];
  let paragraphLines: (readonly MarkdownInline[])[] = [];
  let listKind: 'unordered-list' | 'ordered-list' | null = null;
  let listItems: (readonly MarkdownInline[])[] = [];

  function flushParagraph(): void {
    if (paragraphLines.length > 0) {
      blocks.push({ kind: 'paragraph', lines: paragraphLines });
      paragraphLines = [];
    }
  }

  function flushList(): void {
    if (listKind !== null && listItems.length > 0) {
      blocks.push({ kind: listKind, items: listItems });
      listKind = null;
      listItems = [];
    }
  }

  for (const rawLine of rawLines) {
    const trimmed = rawLine.trim();
    if (!trimmed) {
      flushParagraph();
      flushList();
      continue;
    }

    const headingMatch = /^(#{1,3})\s+(.+)$/.exec(trimmed);
    if (headingMatch?.[1] && headingMatch[2]) {
      flushParagraph();
      flushList();
      const rawLevel = headingMatch[1].length;
      const level: 1 | 2 | 3 = rawLevel === 1 ? 1 : rawLevel === 2 ? 2 : 3;
      blocks.push({
        kind: 'heading',
        level,
        inlines: parseInlineMarkdown(headingMatch[2]),
      });
      continue;
    }

    const ulMatch = /^[-*]\s+(.+)$/.exec(trimmed);
    if (ulMatch?.[1]) {
      flushParagraph();
      if (listKind !== 'unordered-list') {
        flushList();
        listKind = 'unordered-list';
      }
      listItems.push(parseInlineMarkdown(ulMatch[1]));
      continue;
    }

    const olMatch = /^\d+\.\s+(.+)$/.exec(trimmed);
    if (olMatch?.[1]) {
      flushParagraph();
      if (listKind !== 'ordered-list') {
        flushList();
        listKind = 'ordered-list';
      }
      listItems.push(parseInlineMarkdown(olMatch[1]));
      continue;
    }

    flushList();
    paragraphLines.push(parseInlineMarkdown(trimmed));
  }

  flushParagraph();
  flushList();

  return blocks;
}
