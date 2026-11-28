// Resolve prose source coordinates against this research's immutable saved packages.
export type ParagraphRange = { start: number; end: number };
export type SourceMention = { original: string; sourceId: string; round?: number | null; ranges: ParagraphRange[] };
export type SourceDocument = { artifact_id: string; sha256: string; source_id: string; round: number; title: string; paragraphs: string[] };
type Output = { artifact: { id: string; sha256: string; slot: string }; value: unknown };

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

export function buildSourceDocuments(outputs: readonly Output[]): ReadonlyMap<string, SourceDocument> {
  const documents = new Map<string, SourceDocument>();
  const seen = new Set<string>();
  for (const output of outputs) {
    if (output.artifact.slot !== 'corpus' || !record(output.value) || !Array.isArray(output.value.sources)) continue;
    if (!output.artifact.id || !/^[a-f0-9]{64}$/.test(output.artifact.sha256)) continue;
    const round = output.value.round;
    if (typeof round !== 'number' || !Number.isSafeInteger(round) || round < 1) continue;
    for (const source of output.value.sources) {
      if (!record(source) || typeof source.source_id !== 'string') continue;
      const id = source.source_id;
      if (seen.has(id)) { documents.delete(id); continue; }
      seen.add(id);
      if (!record(source.fact) || source.fact.usable !== true || source.fact.source_id !== id) continue;
      if (!Array.isArray(source.paragraphs) || !source.paragraphs.length || !source.paragraphs.every((p): p is string => typeof p === 'string')) continue;
      const title = typeof source.fact.title === 'string' && source.fact.title.trim() ? source.fact.title : source.fact.final_url;
      if (typeof title !== 'string' || !title) continue;
      documents.set(id, { artifact_id: output.artifact.id, sha256: output.artifact.sha256, source_id: id, round, title, paragraphs: source.paragraphs });
    }
  }
  return documents;
}

export function takeSourceMention(text: string, index: number): { mention: SourceMention; end: number } | null {
  if (index > 0 && /[A-Za-z0-9_/:.\-]/.test(text[index - 1])) return null;
  const match = text.slice(index).match(/^(?:包([一二三四五六七八九十百零\d]+)\s*)?(r[1-9]\d*s[1-9]\d*)(?![A-Za-z0-9_])/);
  if (!match) return null;
  let end = index + match[0].length;
  const ranges: ParagraphRange[] = [];
  const first = text.slice(end).match(/^\s+p(\d+)(?:\s*[–—-]\s*(\d+))?/);
  if (!first && /^\s+p/.test(text.slice(end))) return null;
  if (first) {
    ranges.push({ start: Number(first[1]), end: Number(first[2] ?? first[1]) });
    end += first[0].length;
    let next: RegExpMatchArray | null;
    while ((next = text.slice(end).match(/^\s*[、,，]\s*p?(\d+)(?:\s*[–—-]\s*(\d+))?/))) {
      ranges.push({ start: Number(next[1]), end: Number(next[2] ?? next[1]) });
      end += next[0].length;
    }
    const remaining = text.slice(end);
    const continuation = remaining.trimStart();
    if (/^[A-Za-z0-9_]/.test(remaining) || /^(?:[–—~～/\-]|\.\s*(?:\d|\.))/.test(continuation) || /^[、,，]\s*(?:p|[+−\-]|\.\d)/.test(continuation)) return null;
  }
  const round = match[1] === undefined ? undefined : match[1] === '一' ? 1 : match[1] === '二' ? 2 : /^[1-9]\d*$/.test(match[1]) ? Number(match[1]) : null;
  return { mention: { original: text.slice(index, end), sourceId: match[2], round, ranges }, end };
}

export function resolveSourceMention(mention: SourceMention, documents?: ReadonlyMap<string, SourceDocument>): SourceDocument | undefined {
  const source = documents?.get(mention.sourceId);
  if (!source || (mention.round !== undefined && mention.round !== source.round)) return undefined;
  if (!mention.ranges.every(range => Number.isSafeInteger(range.start) && Number.isSafeInteger(range.end) && range.start >= 0 && range.end >= range.start && range.end < source.paragraphs.length)) return undefined;
  return source;
}

export function sourceMentionLabel(source: SourceDocument, ranges: readonly ParagraphRange[]): string {
  const title = source.title.replace(/\s*•\s*Palantir\s*$/, '');
  const positions = ranges.map(range => range.start === range.end ? String(range.start + 1) : `${range.start + 1}–${range.end + 1}`).join('、');
  return `《${title}》${positions ? `（第${positions}段）` : ''}`;
}
