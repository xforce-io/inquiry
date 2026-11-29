/** Block boundaries must be resolved before interpreting inline citation syntax. */
export function fencedBlock(lines: string[], start: number): { language: string; text: string; next: number } | null {
  const opening = lines[start].match(/^ {0,3}(`{3,}|~{3,})([^\r\n]*)$/);
  if (!opening || (opening[1][0] === '`' && opening[2].includes('`'))) return null;
  const marker = opening[1][0];
  const close = new RegExp(`^ {0,3}${marker}{${opening[1].length},}\\s*$`);
  let end = start + 1;
  while (end < lines.length && !close.test(lines[end])) end += 1;
  return { language: opening[2].trim().split(/\s+/)[0].toLowerCase(), text: lines.slice(start + 1, end).join('\n'), next: Math.min(end + 1, lines.length) };
}

export function listItem(line: string): { indent: number; ordered: boolean; start: number; text: string } | null {
  const match = line.match(/^( *)([-+*]|\d+[.)])\s+(.+)$/);
  if (!match) return null;
  const ordered = /^\d/.test(match[2]);
  return { indent: match[1].length, ordered, start: ordered ? Number.parseInt(match[2], 10) : 1, text: match[3] };
}

export function nestedListStart(lines: string[], start: number, parentIndent: number): number | null {
  let next = start;
  while (next < lines.length && !lines[next].trim()) next += 1;
  const item = next < lines.length ? listItem(lines[next]) : null;
  return item && item.indent > parentIndent ? next : null;
}

export function quoteLine(line: string): string | null {
  return line.match(/^ {0,3}>[ \t]?(.*)$/)?.[1] ?? null;
}
