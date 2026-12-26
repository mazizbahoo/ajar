/** A note's Markdown as ranged lines: the part of GFM that Notes renders, everything else literal. Every offset counts
 * UTF-16 units, as strings here do. */
export interface Span {
  start: number;
  end: number;
}
export type Kind =
  | 'blank' | 'paragraph' | 'heading' | 'bullet' | 'ordered' | 'task' | 'quote' | 'rule' | 'fenceOpen' | 'fenceClose' | 'code' | 'table';
export interface Line {
  kind: Kind;
  /** A heading's level, a quote's depth, an item's number; 1 for a checked task. */
  n: number;
  language: string | null;
  /** The whole line with its terminator, so the ranges tile the source. */
  range: Span;
  /** Without leading block syntax and without the terminator. */
  content: Span;
  /** Indentation, block marker and the space after it. */
  marker: Span | null;
  /** `[ ]` or `[x]`. */
  checkbox: Span | null;
  /** How deep a list item is nested. */
  level: number;
}
export type InlineKind = 'strong' | 'emphasis' | 'strongEmphasis' | 'strikethrough' | 'code' | 'link' | 'autolink';
export interface Inline {
  kind: InlineKind;
  destination: string | null;
  range: Span;
  content: Span;
  /** Every run of syntax to hide: the delimiters, and `](url)` of a link. */
  markers: Span[];
}
export interface Markdown {
  text: string;
  lines: Line[];
  /** First and last line of each fenced block, the last inclusive. */
  fences: [number, number][];
}

export const span = (start: number, end: number): Span => ({ start, end });
export const isList = (l: Line) => l.kind === 'bullet' || l.kind === 'ordered' || l.kind === 'task';
export const isFenced = (l: Line) => l.kind === 'fenceOpen' || l.kind === 'fenceClose' || l.kind === 'code';
export const isSpace = (c: string | undefined) => c === ' ' || c === '\t';
export const isDigit = (c: string | undefined) => c !== undefined && c >= '0' && c <= '9';
export const isWhitespace = (c: string) => /^\p{White_Space}$/u.test(c);
/** Half of a surrogate pair is none; delimiters only need to know about the rest. */
export const isAlphanumeric = (c: string) => /^[\p{Alphabetic}\p{N}]$/u.test(c);
const isPunctuation = (c: string | undefined) => c !== undefined && /^[!-/:-@[-`{-~]$/.test(c);
const isBlank = (s: string) => /^[ \t]*$/.test(s);
export const MAX_LEVEL = 6;

export function parse(text: string): Markdown {
  const lines: Line[] = [];
  const indents: number[] = [];
  const fences: [number, number][] = [];
  let open: { marker: string; length: number; at: number } | null = null;
  const lineEnd = /\r\n|[\n\r\u0085\u2028\u2029]/g;
  let start = 0;
  while (start < text.length) {
    lineEnd.lastIndex = start;
    const found = lineEnd.exec(text);
    const contentEnd = found ? found.index : text.length;
    const end = found ? lineEnd.lastIndex : text.length;
    const body = text.slice(start, contentEnd);
    const indent = /^[ \t]*/.exec(body)![0];
    const columns = [...indent].reduce((n, c) => n + (c === '\t' ? 4 : 1), 0);
    const range = span(start, end);
    if (open) {
      const run = columns <= 3 ? runLength(body, indent.length, open.marker) : 0;
      if (run >= open.length && isBlank(body.slice(indent.length + run))) {
        lines.push(whole('fenceClose', range, contentEnd));
        fences.push([open.at, lines.length - 1]);
        open = null;
      } else {
        lines.push(line('code', range, span(start, contentEnd)));
      }
      indents.push(0);
    } else {
      const fence = columns <= 3 && /^(`{3,}|~{3,})(.*)$/su.exec(body.slice(indent.length));
      if (fence && !(fence[1]![0] === '`' && fence[2]!.includes('`'))) {
        open = { marker: fence[1]![0]!, length: fence[1]!.length, at: lines.length };
        const language = /^[ \t]*([^ \t]+)/.exec(fence[2]!)?.[1] ?? null;
        lines.push({ ...whole('fenceOpen', range, contentEnd), language });
        indents.push(0);
      } else {
        lines.push(block(body, range, contentEnd, indent.length, columns));
        indents.push(columns);
      }
    }
    start = end;
  }
  if (open) fences.push([open.at, lines.length - 1]);
  // A caret after the last terminator has to stand on a line, so the empty row is a real one.
  const last = lines.at(-1);
  if (!last || last.content.end < last.range.end) {
    lines.push(line('blank', span(text.length, text.length), span(text.length, text.length)));
    indents.push(0);
  }
  tables(lines, text);
  nest(lines, indents);
  return { text, lines, fences };
}

const line = (kind: Kind, range: Span, content: Span): Line => ({ kind, n: 0, language: null, range, content, marker: null, checkbox: null, level: 0 });
/** All of it is syntax. */
const whole = (kind: Kind, range: Span, end: number): Line => ({ ...line(kind, range, span(end, end)), marker: span(range.start, end) });
function runLength(s: string, from: number, c: string) {
  let end = from;
  while (s[end] === c) end++;
  return end - from;
}

function block(body: string, range: Span, end: number, first: number, columns: number): Line {
  const { start } = range;
  if (isBlank(body)) return line('blank', range, span(start, end));
  const marked = (kind: Kind, n: number, length: number): Line => ({
    ...line(kind, range, span(start + length, end)),
    n,
    marker: span(start, start + length),
  });
  const rest = body.slice(first);
  if (columns <= 3) {
    if (/^([-*_])(?:[ \t]*\1){2,}[ \t]*$/.test(rest)) return whole('rule', range, end);
    const heading = /^(#{1,6})(?:[ \t]|$)/.exec(rest);
    if (heading) return marked('heading', heading[1]!.length, first + heading[0].length);
    const quote = /^(?:> ?)+/.exec(rest);
    if (quote) return marked('quote', quote[0].split('>').length - 1, first + quote[0].length);
  }
  const task = /^[-*+] \[([ xX])\](?:[ \t]|$)/.exec(rest);
  if (task) {
    return { ...marked('task', task[1] === ' ' ? 0 : 1, first + task[0].length), checkbox: span(start + first + 2, start + first + 5) };
  }
  if (/^[-*+][ \t]/.test(rest)) return marked('bullet', 0, first + 2);
  const ordered = /^(\d{1,9})[.)][ \t]/.exec(rest);
  if (ordered) return marked('ordered', Number(ordered[1]), first + ordered[0].length);
  return line('paragraph', range, span(start, end));
}

/** A header row, a delimiter row with as many cells, then every following row with a pipe. */
function tables(lines: Line[], text: string) {
  const cells = (l: Line | undefined) => (l?.kind === 'paragraph' ? tableCells(text.slice(l.content.start, l.content.end)) : null);
  let at = 0;
  while (at + 1 < lines.length) {
    const header = cells(lines[at]);
    const delimiter = header && cells(lines[at + 1]);
    if (!delimiter || delimiter.length !== header.length || !delimiter.every((c) => /^[ \t]*:?-+:?[ \t]*$/.test(c))) {
      at++;
      continue;
    }
    let end = at + 2;
    while (cells(lines[end])) end++;
    for (const row of lines.slice(at, end)) lines[at++] = line('table', row.range, row.content);
  }
}
/** Split on unescaped pipes, without the outer ones; null for a line with no pipe. */
function tableCells(body: string): string[] | null {
  const row = body.replace(/^[ \t]+|[ \t]+$/g, '');
  const cells: string[] = [];
  let cell = '';
  for (const [piece] of row.matchAll(/\\.?|[^\\]/gsu)) {
    if (piece === '|') {
      cells.push(cell);
      cell = '';
    } else cell += piece;
  }
  cells.push(cell);
  if (cells.length === 1) return null;
  if (row.startsWith('|')) cells.shift();
  if (row.endsWith('|') && row.length > 1) cells.pop();
  return cells;
}

/** Depth by a stack of indents, so two spaces, four and tabs all nest. */
function nest(lines: Line[], indents: number[]) {
  let stack: number[] = [];
  lines.forEach((l, i) => {
    if (l.kind === 'blank') return;
    if (!isList(l)) {
      stack = [];
      return;
    }
    const indent = indents[i]!;
    while (stack.length && stack.at(-1)! > indent) stack.pop();
    if (!stack.length || stack.at(-1)! < indent) stack.push(indent);
    l.level = Math.min(stack.length - 1, MAX_LEVEL);
  });
}

/** The line an offset is on, the terminator included; null outside the text. */
export function lineAt(m: Markdown, at: number): number | null {
  const { lines } = m;
  if (at < 0 || at > lines.at(-1)!.range.end) return null;
  let [low, high] = [0, lines.length - 1];
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (lines[middle]!.range.start <= at) low = middle;
    else high = middle - 1;
  }
  return low;
}
/** First line and the one after the last. An empty range touches its own line; one that ends where a line starts does not
 * reach it. */
export function linesIn(m: Markdown, r: Span): [number, number] {
  const first = lineAt(m, r.start);
  if (first === null) return [0, 0];
  const last = r.end > r.start ? lineAt(m, r.end - 1) : first;
  return [first, Math.max(first, last ?? first) + 1];
}

// ---- Inside a line

/** Scanned when asked for: whoever wants them wants one line's. Outer ones come before inner ones. */
export function inlines(m: Markdown, l: Line): Inline[] {
  if (l.kind === 'blank' || l.kind === 'rule' || l.kind === 'table' || isFenced(l)) return [];
  if (!/[*_~`[\\:]/.test(m.text.slice(l.content.start, l.content.end))) return [];
  return scan(m.text, l.content, false).sort((a, b) => a.range.start - b.range.start || b.range.end - a.range.end);
}

const inline = (kind: InlineKind, range: Span, content: Span, markers: Span[], destination: string | null = null): Inline => ({ kind, destination, range, content, markers });

function scan(text: string, content: Span, inLabel: boolean): Inline[] {
  const found: Inline[] = [];
  const blocked = new Set<number>();
  const blockOff = (from: number, to: number) => {
    for (let i = from; i < to; i++) blocked.add(i);
  };
  let i = content.start;
  while (i < content.end) {
    const c = text[i];
    if (c === '\\' && i + 1 < content.end && isPunctuation(text[i + 1])) {
      blockOff(i, i + 2);
      i += 2;
      continue;
    }
    if (c === '`') {
      const end = codeSpan(text, i, content.end, found);
      blockOff(i, end);
      i = end;
      continue;
    }
    if (c === '[' && !inLabel) {
      const link = linkAt(text, i, content.end);
      if (link) {
        const label = span(i + 1, link.label);
        if (i > content.start && text[i - 1] === '!') blockOff(i - 1, link.end);
        else {
          found.push(inline('link', span(i, link.end), label, [span(i, i + 1), span(link.label, link.end)], text.slice(link.label + 2, link.end - 1)));
          found.push(...scan(text, label, true));
          blockOff(i, link.end);
        }
        i = link.end;
        continue;
      }
    }
    const end = inLabel ? null : autolinkEnd(text, i, content);
    if (end !== null) {
      found.push(inline('autolink', span(i, end), span(i, end), []));
      blockOff(i, end);
      i = end;
      continue;
    }
    i++;
  }
  return [...found, ...emphasis(text, content, blocked)];
}

/** Backticks that never close are plain text, and scanning goes on after them. */
function codeSpan(text: string, start: number, limit: number, found: Inline[]): number {
  const runEnd = (from: number) => {
    let end = from;
    while (end < limit && text[end] === '`') end++;
    return end;
  };
  const open = runEnd(start);
  for (let i = open; i < limit; ) {
    if (text[i] !== '`') {
      i++;
      continue;
    }
    const close = runEnd(i);
    if (close - i === open - start) {
      found.push(inline('code', span(start, close), span(open, i), [span(start, open), span(i, close)]));
      return close;
    }
    i = close;
  }
  return open;
}

function linkAt(text: string, open: number, limit: number): { label: number; end: number } | null {
  let depth = 0;
  let label = -1;
  let i = open;
  for (; i < limit && label < 0; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === '[') depth++;
    else if (text[i] === ']' && --depth === 0) label = i;
  }
  if (label < 0 || label + 1 >= limit || text[label + 1] !== '(') return null;
  let nested = 0;
  for (i = label + 2; i < limit; i++) {
    const c = text[i]!;
    if (isWhitespace(c)) return null;
    if (c === '\\') i++;
    else if (c === '(') nested++;
    else if (c === ')' && nested-- === 0) return { label, end: i + 1 };
  }
  return null;
}

/** A bare address counts only with its scheme, and without the punctuation of the sentence around it. */
function autolinkEnd(text: string, start: number, content: Span): number | null {
  if (text[start] !== 'h' && text[start] !== 'H') return null;
  if (start > content.start && isAlphanumeric(text[start - 1]!)) return null;
  const match = /^(https?:\/\/)\P{White_Space}*/iu.exec(text.slice(start, content.end));
  if (!match) return null;
  let link = match[0];
  const count = (c: string) => link.split(c).length - 1;
  while (link.length > match[1]!.length) {
    if (/[.,;:!?*_~]$/.test(link) || (link.endsWith(')') && count(')') > count('('))) link = link.slice(0, -1);
    else break;
  }
  return link.length > match[1]!.length ? start + link.length : null;
}

/** Runs of a delimiter pair with the nearest open run of the same one, as in CommonMark. */
function emphasis(text: string, content: Span, blocked: Set<number>): Inline[] {
  const found: Inline[] = [];
  const openers: { c: string; start: number; end: number }[] = [];
  let i = content.start;
  while (i < content.end) {
    const c = text[i]!;
    if (blocked.has(i) || (c !== '*' && c !== '_' && c !== '~')) {
      i++;
      continue;
    }
    const run = { c, start: i, end: i + 1 };
    while (run.end < content.end && text[run.end] === c && !blocked.has(run.end)) run.end++;
    i = run.end;
    if (c === '~' && run.end - run.start !== 2) continue;
    const before = run.start > content.start ? text[run.start - 1]! : null;
    const after = run.end < content.end ? text[run.end]! : null;
    let canOpen = after !== null && !isWhitespace(after);
    let canClose = before !== null && !isWhitespace(before);
    if (c === '_') {
      canOpen &&= !(before !== null && isAlphanumeric(before));
      canClose &&= !(after !== null && isAlphanumeric(after));
    }
    if (run.end - run.start > 3 && canOpen !== canClose) {
      if (canOpen) run.start = run.end - 3;
      else run.end = run.start + 3;
    }
    while (canClose && run.end > run.start) {
      const at = openers.findLastIndex((o) => o.c === c);
      if (at < 0) break;
      const opener = openers[at]!;
      const use = c === '~' ? 2 : Math.min(opener.end - opener.start, run.end - run.start, 3);
      const [open, close] = [span(opener.end - use, opener.end), span(run.start, run.start + use)];
      const kind = c === '~' ? 'strikethrough' : use === 1 ? 'emphasis' : use === 2 ? 'strong' : 'strongEmphasis';
      found.push(inline(kind, span(open.start, close.end), span(open.end, close.start), [open, close]));
      opener.end -= use;
      run.start += use;
      openers.splice(opener.end > opener.start ? at + 1 : at);
    }
    if (canOpen && run.end > run.start) openers.push(run);
  }
  return found;
}
