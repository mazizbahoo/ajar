import {
  inlines, isAlphanumeric, isDigit, isFenced, isList, isSpace, isWhitespace, lineAt, linesIn, MAX_LEVEL, parse, span,
  type Inline, type InlineKind, type Line, type Markdown, type Span,
} from './markdown.ts';

export type InlineStyle = 'bold' | 'italic' | 'strikethrough' | 'code';
export type ListStyle = 'bullet' | 'ordered' | 'task';
export type Action =
  | { do: 'newline' | 'deleteBackward' | 'indent' | 'outdent' | 'link' | 'codeBlock' | 'quote' | 'typedSpace' }
  | { do: 'inline'; style: InlineStyle }
  /** Level 0 makes it a plain paragraph again. */
  | { do: 'heading'; level: number }
  | { do: 'list'; style: ListStyle }
  | { do: 'task'; line: number }
  | { do: 'pasteUrl'; url: string };

/** One replacement, and the selection after it. */
export interface Plan {
  range: Span;
  text: string;
  selection: Span;
}
/** What the selection carries already: each is what its toggle would take away. */
export interface Formatting {
  /** 0 where every line is a paragraph, null where they differ or can't be headings. */
  heading: number | null;
  inline: InlineStyle[];
  link: boolean;
  codeBlock: boolean;
  quote: boolean;
  list: ListStyle | null;
}
interface Edit {
  range: Span;
  text: string;
}

const INDENT = '    ';
const STYLES: InlineStyle[] = ['bold', 'italic', 'strikethrough', 'code'];
const DELIMITER = { bold: '**', italic: '_', strikethrough: '~~', code: '`' };
const KINDS: Record<InlineStyle, InlineKind[]> = {
  bold: ['strong', 'strongEmphasis'],
  italic: ['emphasis', 'strongEmphasis'],
  strikethrough: ['strikethrough'],
  code: ['code'],
};
const same = (a: Span, b: Span) => a.start === b.start && a.end === b.end;
const isEmpty = (s: Span) => s.start === s.end;
const listStyle = (l: Line) => (isList(l) ? (l.kind as ListStyle) : null);
const listMarker = (style: ListStyle, bullet: string) => (style === 'ordered' ? '1. ' : style === 'task' ? `${bullet} [ ] ` : `${bullet} `);
const headingMarker = (level: number) => (level ? `${'#'.repeat(level)} ` : '');
const isWebUrl = (s: string) => /^https?:\/\/\P{White_Space}+$/iu.test(s) && URL.canParse(s);

/** Null means that it is not ours, and the key does what it always does. */
export function plan(m: Markdown, action: Action, selection: Span): Plan | null {
  if (selection.end > m.text.length) return null;
  const d = new Document(m);
  switch (action.do) {
    case 'newline': return d.newline(selection);
    case 'deleteBackward': return d.deleteBackward(selection);
    case 'indent': return d.indent(selection);
    case 'outdent': return d.outdent(selection);
    case 'inline': return d.inline(action.style, selection);
    case 'link': return d.link(selection);
    case 'heading': return d.heading(action.level, selection);
    case 'list': return d.list(action.style, selection);
    case 'codeBlock': return d.codeBlock(selection);
    case 'quote': return d.quote(selection);
    case 'task': return d.task(action.line, selection);
    case 'typedSpace': return d.typedSpace(selection);
    case 'pasteUrl': return d.pasteUrl(action.url, selection);
  }
}
export function formatting(m: Markdown, selection: Span): Formatting {
  return new Document(m).formatting(selection);
}
export const apply = (text: string, p: Plan) => text.slice(0, p.range.start) + p.text + text.slice(p.range.end);

class Document {
  readonly m: Markdown;
  readonly text: string;
  constructor(m: Markdown) {
    this.m = m;
    this.text = m.text;
  }
  private slice(s: Span) {
    return this.text.slice(s.start, s.end);
  }
  private touched(selection: Span): number[] {
    const [first, end] = linesIn(this.m, selection);
    return Array.from({ length: end - first }, (_, i) => first + i);
  }
  private indentEnd(l: Line) {
    let at = l.range.start;
    while (at < l.content.end && isSpace(this.text[at])) at++;
    return at;
  }
  /** `007.` is wider than its number. */
  private digitsEnd(from: number) {
    while (isDigit(this.text[from])) from++;
    return from;
  }
  private caretLine(selection: Span): Line | null {
    const at = isEmpty(selection) ? lineAt(this.m, selection.start) : null;
    return at === null ? null : this.m.lines[at]!;
  }

  // ---- Lists and quotes

  newline(selection: Span): Plan | null {
    const [line, caret] = [this.caretLine(selection), selection.start];
    if (!line?.marker || caret < line.content.start) return null;
    const isBare = [...this.slice(line.content)].every(isWhitespace);
    if (isList(line)) {
      if (isBare) return line.level ? this.outdent(selection) : this.removeMarker(line);
      const text = `\n${this.text.slice(line.range.start, this.indentEnd(line))}${this.nextMarker(line)}`;
      return renumbered(this, insert(text, caret));
    }
    if (line.kind !== 'quote') return null;
    if (isBare) return { range: line.marker, text: '', selection: span(line.range.start, line.range.start) };
    return insert(`\n${this.slice(line.marker)}`, caret);
  }
  deleteBackward(selection: Span): Plan | null {
    const line = this.caretLine(selection);
    if (!line?.marker || selection.start !== line.content.start || selection.start <= line.range.start) return null;
    if (isList(line)) return line.level ? this.outdent(selection) : this.removeMarker(line);
    return line.kind === 'quote' ? { range: line.marker, text: '', selection: span(line.range.start, line.range.start) } : null;
  }
  private removeMarker(line: Line): Plan {
    return renumbered(this, { range: line.marker!, text: '', selection: span(line.range.start, line.range.start) });
  }
  private nextMarker(line: Line) {
    const start = this.indentEnd(line);
    if (line.kind === 'ordered') return `${line.n + 1}${this.text[this.digitsEnd(start)]} `;
    return `${this.text[start]}${line.kind === 'task' ? ' [ ] ' : ' '}`;
  }
  indent(selection: Span): Plan | null {
    const at = this.touched(selection);
    const lines = at.map((i) => this.m.lines[i]!);
    if (!lines.length || !lines.every((l) => isList(l) && l.level < MAX_LEVEL)) return null;
    // Only under an item that is as deep already.
    const parent = this.m.lines.slice(0, at[0]).findLast((l) => l.kind !== 'blank');
    if (!parent || !isList(parent) || lines[0]!.level > parent.level) return null;
    return this.renumberedEdits(lines.map((l) => ({ range: span(l.range.start, l.range.start), text: INDENT })), selection);
  }
  outdent(selection: Span): Plan | null {
    const lines = this.touched(selection).map((i) => this.m.lines[i]!);
    if (!lines.length || !lines.every(isList)) return null;
    const edits = lines.map((l) => {
      const { start } = l.range;
      const length = this.text[start] === '\t' ? 1 : /^ {0,4}/.exec(this.text.slice(start, this.indentEnd(l)))![0].length;
      return { range: span(start, start + length), text: '' };
    });
    return this.renumberedEdits(edits, selection);
  }
  list(style: ListStyle, selection: Span): Plan | null {
    const at = this.touched(selection);
    const edits: Edit[] = [];
    for (const i of at) {
      const l = this.m.lines[i]!;
      const start = this.indentEnd(l);
      if (l.kind === 'paragraph' || (l.kind === 'blank' && at.length === 1)) edits.push({ range: span(start, start), text: listMarker(style, '-') });
      else if (isList(l)) {
        const bullet = l.kind === 'ordered' ? '-' : this.text[start]!;
        edits.push({ range: span(start, l.content.start), text: l.kind === style ? '' : listMarker(style, bullet) });
      }
    }
    return this.renumberedEdits(edits, selection);
  }
  task(at: number, selection: Span): Plan | null {
    const line = this.m.lines[at];
    if (line?.kind !== 'task') return null;
    const mark = line.checkbox!.start + 1;
    return { range: span(mark, mark + 1), text: line.n ? ' ' : 'x', selection };
  }
  typedSpace(selection: Span): Plan | null {
    const line = this.caretLine(selection);
    if (line?.kind !== 'paragraph') return null;
    const start = this.indentEnd(line);
    const range = span(start, selection.start);
    if (!['[]', '[ ]'].includes(this.slice(range))) return null;
    return { range, text: '- [ ] ', selection: span(start + 6, start + 6) };
  }

  // ---- Headings, inline styles and links

  heading(level: number, selection: Span): Plan | null {
    const edits: Edit[] = [];
    for (const i of this.touched(selection)) {
      const l = this.m.lines[i]!;
      if (l.kind === 'heading') edits.push({ range: l.marker!, text: headingMarker(l.n === level ? 0 : level) });
      else if (l.kind === 'paragraph' && level) edits.push({ range: span(l.range.start, this.indentEnd(l)), text: headingMarker(level) });
    }
    return this.plan(edits, selection);
  }
  inline(style: InlineStyle, selection: Span): Plan | null {
    const at = this.styledLine(selection);
    if (!at) return null;
    const { line, range } = at;
    const trimmed = this.trim(range);
    if (!isEmpty(range) && isEmpty(trimmed)) return null;
    const found = this.removable(style, range, line);
    if (found) {
      const edits = found.markers.map((marker) => {
        const length = found.kind === 'strongEmphasis' ? (style === 'bold' ? 2 : 1) : marker.end - marker.start;
        return { range: span(marker.start, marker.start + length), text: '' };
      });
      return this.plan(edits, trimmed);
    }
    const around = isEmpty(range) ? this.word(range.start, line) : trimmed;
    const inner = this.slice(around);
    const [open, close] = style === 'code' && inner.includes('`') ? ['`` ', ' ``'] : [DELIMITER[style], DELIMITER[style]];
    const kept = isEmpty(range) ? range : trimmed;
    return { range: around, text: open + inner + close, selection: span(kept.start + open.length, kept.end + open.length) };
  }
  link(selection: Span): Plan | null {
    const at = this.styledLine(selection);
    if (!at) return null;
    const { line, range } = at;
    const around = this.linkAround(range, line);
    if (around) return this.plan(around.markers.map((r) => ({ range: r, text: '' })), range);
    const text = this.slice(range);
    if (text && !isWebUrl(text)) {
      const url = range.start + text.length + 3;
      return { range, text: `[${text}](url)`, selection: span(url, url + 3) };
    }
    return { range, text: `[](${text || 'url'})`, selection: span(range.start + 1, range.start + 1) };
  }
  pasteUrl(pasted: string, selection: Span): Plan | null {
    const url = pasted.trim();
    const at = this.styledLine(selection);
    if (!isWebUrl(url) || isEmpty(selection) || !at || !same(at.range, selection)) return null;
    const overlaps = (i: Inline) => (i.kind === 'link' || i.kind === 'code') && i.range.start < selection.end && selection.start < i.range.end;
    if (inlines(this.m, at.line).some(overlaps)) return null;
    const text = `[${this.slice(selection)}](${url})`;
    const end = selection.start + text.length;
    return { range: selection, text, selection: span(end, end) };
  }
  /** What a toggle takes away: exactly the selection, or whatever is around the caret. */
  private removable(style: InlineStyle, range: Span, line: Line): Inline | undefined {
    const trimmed = this.trim(range);
    if (!isEmpty(range) && isEmpty(trimmed)) return undefined;
    return inlines(this.m, line).findLast((i) => {
      if (!KINDS[style].includes(i.kind)) return false;
      return isEmpty(range) ? i.content.start <= range.start && range.start <= i.content.end : same(i.content, trimmed) || same(i.range, trimmed);
    });
  }
  private linkAround(range: Span, line: Line) {
    return inlines(this.m, line).findLast((i) => i.kind === 'link' && i.range.start <= range.start && range.end <= i.range.end);
  }
  private word(caret: number, line: Line): Span {
    let [start, end] = [caret, caret];
    while (start > line.content.start && isAlphanumeric(this.text[start - 1]!)) start--;
    while (end < line.content.end && isAlphanumeric(this.text[end]!)) end++;
    return span(start, end);
  }
  /** The one line an inline gesture acts on, with the selection kept to its content. */
  private styledLine(selection: Span): { line: Line; range: Span } | null {
    const at = this.touched(selection);
    if (at.length !== 1) return null;
    const line = this.m.lines[at[0]!]!;
    if (isFenced(line) || line.kind === 'rule' || line.kind === 'table') return null;
    const end = Math.min(selection.end, line.content.end);
    return selection.start <= end ? { line, range: span(selection.start, end) } : null;
  }
  private trim({ start, end }: Span): Span {
    while (start < end && isWhitespace(this.text[start]!)) start++;
    while (end > start && isWhitespace(this.text[end - 1]!)) end--;
    return span(start, end);
  }

  // ---- Code blocks and quotes

  quote(selection: Span): Plan | null {
    const lines = this.quotable(this.touched(selection)).map((i) => this.m.lines[i]!);
    const removing = lines.every((l) => l.kind === 'quote');
    const edits = lines.flatMap((l): Edit[] => {
      const start = this.indentEnd(l);
      if (removing) return [{ range: span(start, start + (this.text[start + 1] === ' ' ? 2 : 1)), text: '' }];
      return l.kind === 'quote' ? [] : [{ range: span(start, start), text: '> ' }];
    });
    return this.plan(edits, selection);
  }
  codeBlock(selection: Span): Plan | null {
    const at = this.touched(selection);
    const block = this.fenceAround(at);
    if (block) return this.unfence(block, selection);
    const lines = at.map((i) => this.m.lines[i]!);
    if (!lines.length || lines.some(isFenced)) return null;
    const { start } = lines[0]!.range;
    if (lines.length === 1 && lines[0]!.kind === 'blank') return { range: span(start, start), text: '```\n\n```', selection: span(start + 4, start + 4) };
    const body = span(start, lines.at(-1)!.content.end);
    const kept = isEmpty(selection) ? selection : body;
    return { range: body, text: `\`\`\`\n${this.slice(body)}\n\`\`\``, selection: span(kept.start + 4, kept.end + 4) };
  }
  /** A closing fence on the last line has no terminator, so it takes the one before it. */
  private unfence([first, last]: [number, number], selection: Span): Plan | null {
    const [open, close] = [this.m.lines[first]!, this.m.lines[last]!];
    if (last <= first || close.kind !== 'fenceClose') return this.plan([{ range: open.range, text: '' }], selection);
    const closing = close.content.end < close.range.end ? close.range : span(close.range.start - 1, close.range.end);
    if (closing.start < open.range.end) return this.plan([{ range: span(open.range.start, close.range.end), text: '' }], selection);
    return this.plan([{ range: open.range, text: '' }, { range: closing, text: '' }], selection);
  }
  /** Not fenced lines, tables or rules, and a blank line only where it is all there is. */
  private quotable(at: number[]) {
    return at.filter((i) => {
      const l = this.m.lines[i]!;
      return l.kind === 'blank' ? at.length === 1 : !isFenced(l) && l.kind !== 'rule' && l.kind !== 'table';
    });
  }
  private fenceAround(at: number[]) {
    return at.length ? this.m.fences.find(([open, close]) => open <= at[0]! && at.at(-1)! <= close) : undefined;
  }

  formatting(selection: Span): Formatting {
    const at = this.touched(selection);
    const lines = at.map((i) => this.m.lines[i]!);
    const levels = lines.flatMap((l) => (l.kind === 'heading' ? [l.n] : l.kind === 'paragraph' ? [0] : []));
    const listed = (lines.length > 1 ? lines.filter((l) => l.kind !== 'blank') : lines).map(listStyle);
    const quotable = this.quotable(at);
    const styled = this.styledLine(selection);
    return {
      heading: levels.length && levels.every((l) => l === levels[0]) ? levels[0]! : null,
      inline: styled ? STYLES.filter((s) => this.removable(s, styled.range, styled.line)) : [],
      link: !!styled && !!this.linkAround(styled.range, styled.line),
      codeBlock: !!this.fenceAround(at),
      quote: quotable.length > 0 && quotable.every((i) => this.m.lines[i]!.kind === 'quote'),
      list: listed.length && listed.every((s) => s === listed[0]) ? listed[0]! : null,
    };
  }

  // ---- Putting edits together

  private renumberedEdits(edits: Edit[], selection: Span) {
    const p = this.plan(edits, selection);
    return p && renumbered(this, p);
  }
  /** Edits in order as one replacement; the selection stays on the text it was on. */
  plan(all: Edit[], selection: Span): Plan | null {
    const edits = all.filter((e) => !isEmpty(e.range) || e.text);
    if (!edits.length) return null;
    const range = span(edits[0]!.range.start, edits.at(-1)!.range.end);
    let [text, cursor] = ['', range.start];
    for (const e of edits) {
      text += this.text.slice(cursor, e.range.start) + e.text;
      cursor = e.range.end;
    }
    const start = moved(selection.start, edits);
    return { range, text, selection: span(start, Math.max(start, moved(selection.end, edits))) };
  }
  /** Each level counts on from its first number; a shallower line starts the deeper ones over. */
  numbers(around: Span): Edit[] {
    const { lines } = this.m;
    let [first, end] = linesIn(this.m, around);
    const goesOn = (l: Line | undefined) => !!l && (isList(l) || l.kind === 'blank');
    while (goesOn(lines[first - 1])) first--;
    while (goesOn(lines[end])) end++;
    let next = new Map<number, number>();
    const edits: Edit[] = [];
    for (const l of lines.slice(first, end)) {
      if (l.kind === 'blank') continue;
      if (!isList(l)) {
        next.clear();
        continue;
      }
      next = new Map([...next].filter(([level]) => level < l.level || (l.kind === 'ordered' && level === l.level)));
      if (l.kind !== 'ordered') continue;
      const expected = next.get(l.level) ?? l.n;
      next.set(l.level, expected + 1);
      const start = this.indentEnd(l);
      if (expected !== l.n) edits.push({ range: span(start, this.digitsEnd(start)), text: String(expected) });
    }
    return edits;
  }
}

function insert(text: string, at: number): Plan {
  return { range: span(at, at), text, selection: span(at + text.length, at + text.length) };
}
/** Puts the new numbers of the lists it touches into the same replacement, so one undo takes both back. */
function renumbered(d: Document, p: Plan): Plan {
  const edited = apply(d.text, p);
  const written = span(p.range.start, p.range.start + p.text.length);
  const after = new Document(parse(edited));
  const fixes = after.plan(after.numbers(written), p.selection);
  if (!fixes) return p;
  const delta = p.text.length - (p.range.end - p.range.start);
  const start = Math.min(p.range.start, fixes.range.start);
  const end = fixes.range.end > written.end ? fixes.range.end - delta : p.range.end;
  const final = apply(edited, fixes);
  return { range: span(start, end), text: final.slice(start, final.length - (d.text.length - end)), selection: fixes.selection };
}
function moved(at: number, edits: Edit[]): number {
  let offset = 0;
  for (const { range, text } of edits) {
    if (at >= range.end) offset += text.length - (range.end - range.start);
    else if (at <= range.start) break;
    else return range.start + offset + Math.min(at - range.start, text.length);
  }
  return at + offset;
}
