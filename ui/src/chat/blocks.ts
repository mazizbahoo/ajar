import { holdingBackUnclosed, typeset } from './maths.ts';

/** One block of a reply; what is within a line stays as it was written. */
export type Block =
  | { t: 'heading'; level: number; text: string }
  | { t: 'paragraph'; text: string }
  /** `start` is of a numbered list. */
  | { t: 'list'; start: number | null; items: Item[] }
  | { t: 'code'; language: string | null; text: string }
  | { t: 'quote'; blocks: Block[] }
  | { t: 'table'; header: string[]; align: Align[]; rows: string[][] }
  | { t: 'math'; tex: string; source: string }
  /** A display equation still streaming in, held back until its closing mark arrives. */
  | { t: 'pendingMath' }
  | { t: 'rule' };
export interface Item {
  blocks: Block[];
  /** Set only by a task's box, so an ordinary item keeps its mark. */
  checked: boolean | null;
}
export type Align = 'left' | 'center' | 'right';

/** Tolerates a stream's half-written text; `midStream` holds back an equation still arriving. */
export function parse(markdown: string, midStream = false): Block[] {
  return new Reader(markdown.replaceAll('\r\n', '\n').split('\n'), midStream).blocks();
}

const isBlank = (line: string) => !line.trim();
/** Leading whitespace, in characters. */
const indentOf = (line: string) => /^[ \t]*/.exec(line)![0].length;
const dedent = (line: string, by: number) => line.slice(Math.min(by, indentOf(line)));

class Reader {
  private index = 0;
  private readonly lines: string[];
  private readonly midStream: boolean;

  constructor(lines: string[], midStream: boolean) {
    this.lines = lines;
    this.midStream = midStream;
  }
  /** A stream that has just sent a newline ends on an empty line, which proves nothing yet. */
  private onlyBlankFrom(position: number) {
    return this.lines.slice(position).every(isBlank);
  }
  /** Past the last text of a reply still streaming, where an open equation may yet close. */
  private get isAtStreamEnd() {
    return this.midStream && this.onlyBlankFrom(this.index);
  }
  private heldBack(text: string) {
    return this.isAtStreamEnd ? holdingBackUnclosed(text) : text;
  }
  private peek(offset = 0): string | undefined {
    return this.lines[this.index + offset];
  }

  blocks(): Block[] {
    const all: Block[] = [];
    for (let line = this.peek(); line !== undefined; line = this.peek()) {
      if (isBlank(line)) {
        this.index += 1;
        continue;
      }
      const block = this.block(line);
      if (block) all.push(block);
    }
    return all;
  }
  private block(line: string): Block | null {
    const fence = fenceOf(line);
    if (fence) return this.code(fence);
    const math = this.math();
    if (math) return math;
    if (isRule(line)) {
      this.index += 1;
      return { t: 'rule' };
    }
    const heading = headingOf(line);
    if (heading) {
      this.index += 1;
      return { t: 'heading', level: heading.level, text: this.heldBack(heading.text) };
    }
    if (isQuote(line)) return this.quote();
    const table = this.table();
    if (table) return table;
    const marker = markerOf(line);
    return marker ? this.list(marker) : this.paragraph();
  }
  private code(fence: Fence): Block {
    this.index += 1;
    const body: string[] = [];
    for (let line = this.peek(); line !== undefined && !closes(line, fence); line = this.peek()) {
      body.push(dedent(line, fence.indent));
      this.index += 1;
    }
    if (this.peek() !== undefined) this.index += 1;
    while (body.length && isBlank(body.at(-1)!)) body.pop();
    return { t: 'code', language: fence.language, text: body.join('\n') };
  }
  /** `$$` or `\[` opening a line; unclosed, a stray one stays a paragraph showing its source. */
  private math(): Block | null {
    const fence = mathFence(this.peek()!);
    if (!fence) return null;
    let rest = fence.rest;
    const body: string[] = [];
    let offset = 0;
    for (;;) {
      const close = rest.indexOf(fence.closer);
      if (close >= 0) {
        if (!isBlank(rest.slice(close + fence.closer.length))) return null;
        body.push(rest.slice(0, close));
        break;
      }
      body.push(rest);
      offset += 1;
      if (this.midStream && this.onlyBlankFrom(this.index + offset)) {
        this.index = this.lines.length;
        return { t: 'pendingMath' };
      }
      // Text after a blank line proves the opener stray: display maths never spans one.
      const line = this.peek(offset);
      if (line === undefined || isBlank(line)) return null;
      rest = line;
    }
    const source = this.lines.slice(this.index, this.index + offset + 1).join('\n').replace(/^[ \t]+|[ \t]+$/g, '');
    this.index += offset + 1;
    const tex = body.join('\n').trim();
    if (!tex) return { t: 'paragraph', text: source };
    return typeset(tex) ? { t: 'math', tex, source } : { t: 'code', language: 'latex', text: tex };
  }
  private quote(): Block {
    const inner: string[] = [];
    for (let line = this.peek(); line !== undefined; line = this.peek()) {
      if (isQuote(line)) inner.push(line.replace(/^[ \t]*> ?/, ''));
      else if (isBlank(line) || startsBlock(line, false)) break;
      else inner.push(line);
      this.index += 1;
    }
    return { t: 'quote', blocks: this.nested(inner) };
  }
  private nested(lines: string[]) {
    return new Reader(lines, this.isAtStreamEnd).blocks();
  }
  private table(): Block | null {
    const align = this.startsTable();
    if (!align) return null;
    const header = cellsOf(this.peek()!);
    if (header.length !== align.length) return null;
    this.index += 2;
    const rows: string[][] = [];
    for (let line = this.peek(); line !== undefined && !isBlank(line) && line.includes('|'); line = this.peek()) {
      const cells = cellsOf(line);
      this.index += 1;
      // Only the cell the stream is writing into can end in the middle of an equation.
      cells.push(this.heldBack(cells.pop()!));
      rows.push(header.map((_, i) => cells[i] ?? ''));
    }
    return { t: 'table', header, align, rows };
  }
  private startsTable(): Align[] | null {
    const delimiter = this.peek(1);
    return this.peek()?.includes('|') && delimiter !== undefined ? alignOf(delimiter) : null;
  }
  private list(first: Marker): Block {
    const items: Item[] = [];
    for (let line = this.peek(); line !== undefined; line = this.peek()) {
      const marker = markerOf(line);
      if (!marker || (marker.number === null) !== (first.number === null) || marker.indent > first.indent + 1) break;
      this.index += 1;
      items.push(this.item(line, marker));
    }
    return { t: 'list', start: first.number, items };
  }
  private item(first: string, marker: Marker): Item {
    const body = [first.slice(marker.content)];
    for (let line = this.peek(); line !== undefined; line = this.peek()) {
      if (isBlank(line)) {
        const next = this.peek(1);
        if (next === undefined || isBlank(next) || indentOf(next) < marker.content) break;
      } else if (indentOf(line) < marker.content && startsBlock(line, false)) {
        break;
      }
      body.push(dedent(line, marker.content));
      this.index += 1;
    }
    const blocks = this.nested(body);
    const head = blocks[0];
    const box = head?.t === 'paragraph' && /^\[([ xX])\](?: ([\s\S]*))?$/.exec(head.text);
    if (!box) return { blocks, checked: null };
    blocks[0] = { t: 'paragraph', text: box[2] ?? '' };
    return { blocks, checked: box[1] !== ' ' };
  }
  /** Null when all it holds so far is an equation still arriving. */
  private paragraph(): Block | null {
    const body: string[] = [];
    for (let line = this.peek(); line !== undefined && !isBlank(line); line = this.peek()) {
      if (body.length && (startsBlock(line, true) || this.startsTable())) break;
      body.push(line.trim());
      this.index += 1;
    }
    const text = this.heldBack(body.join('\n'));
    return isBlank(text) ? null : { t: 'paragraph', text };
  }
}

// ---- What a line is

interface Fence {
  mark: string;
  length: number;
  indent: number;
  language: string | null;
}
function fenceOf(line: string): Fence | null {
  const m = /^([ \t]*)(`{3,}|~{3,})(.*)$/.exec(line);
  if (!m || (m[2]![0] === '`' && m[3]!.includes('`'))) return null;
  return { mark: m[2]![0]!, length: m[2]!.length, indent: m[1]!.length, language: m[3]!.trim().split(' ')[0] || null };
}
function closes(line: string, fence: Fence) {
  const m = /^[ \t]*(`+|~+)\s*$/.exec(line);
  return m !== null && m[1]![0] === fence.mark && m[1]!.length >= fence.length;
}
const isRule = (line: string) => /^([-*_])\1{2,}$/.test(line.replace(/\s/g, ''));
function headingOf(line: string) {
  const m = /^[ \t]*(#{1,6})(?: (.*))?$/.exec(line);
  // A closing run of hashes counts only when spaced off the text, so `# C#` keeps its own.
  return m && { level: m[1]!.length, text: (m[2] ?? '').trim().replace(/ #+$/, '').trim() };
}
const isQuote = (line: string) => /^[ \t]*>/.test(line);

/** The mark a display equation opens its line with, and what follows it there. */
function mathFence(line: string) {
  const body = line.trim();
  if (body.startsWith('$$')) return { closer: '$$', rest: body.slice(2) };
  return body.startsWith('\\[') ? { closer: '\\]', rest: body.slice(2) } : null;
}
/** A line that closes its own equation and then carries on is prose, not a display block. */
function opensMath(line: string) {
  const fence = mathFence(line);
  if (!fence) return false;
  const close = fence.rest.indexOf(fence.closer);
  return close < 0 || isBlank(fence.rest.slice(close + fence.closer.length));
}
interface Marker {
  indent: number;
  /** Where the item's own content starts, and what its later lines are moved back by. */
  content: number;
  number: number | null;
}
function markerOf(line: string): Marker | null {
  const m = /^([ \t]*)([-*+]|(\d{1,9})[.)])(?:( +)|$)/.exec(line);
  if (!m) return null;
  const indent = m[1]!.length;
  return { indent, content: indent + m[2]!.length + (m[4]?.length ?? 1), number: m[3] === undefined ? null : +m[3] };
}
/** `interrupting` is CommonMark's rule that only a `1.` may cut a paragraph short. */
function startsBlock(line: string, interrupting: boolean) {
  if (fenceOf(line) || isRule(line) || headingOf(line) || isQuote(line) || opensMath(line)) return true;
  const marker = markerOf(line);
  return marker !== null && (!interrupting || marker.number === null || marker.number === 1);
}
function cellsOf(line: string): string[] {
  let body = line.trim();
  if (body.startsWith('|')) body = body.slice(1);
  if (body.endsWith('|') && !body.endsWith('\\|')) body = body.slice(0, -1);
  return (body.match(/(?:\\[\s\S]?|[^\\|])*\|?/g) ?? [])
    .filter((c, i, all) => c !== '' || i === 0 || all[i - 1]!.endsWith('|'))
    .map((c, i, all) => (i < all.length - 1 ? c.slice(0, -1) : c).trim());
}
/** The bar is required: without it a lone `---` under a line of prose is a rule, not a table. */
function alignOf(line: string): Align[] | null {
  if (!line.includes('|')) return null;
  const cells = cellsOf(line);
  if (!cells.every((c) => /^:*-+:*$/.test(c))) return null;
  return cells.map((c) => (c.endsWith(':') ? (c.startsWith(':') ? 'center' : 'right') : 'left'));
}
