import { apply, formatting, plan, type Action, type Formatting } from './editing.ts';
import { inlines, isFenced, isList, parse, span, type Line, type Markdown, type Span } from './markdown.ts';
import { hidesMarker, restingCaret, revealed } from './reveal.ts';

/** What a click may open. */
const OPENABLE = /^(https?|mailto):/i;
const BREAK = /(?:\r\n|[\n\r\u0085\u2028\u2029])$/;
/** A glyph's outer part at a link's end takes the caret instead of opening it. */
const LINK_EDGE = 0.3;

interface Listener {
  edited(source: string): void;
  moved(formatting: Formatting | null, caret: number): void;
  open(url: string): void;
}
interface Step {
  range: Span;
  was: string;
  now: string;
  before: Span;
  after: Span;
  typed: boolean;
}
interface Drawn {
  key: string;
  element: HTMLElement;
}
interface Piece {
  text: string;
  look: string[];
  url?: string;
}

const EMPTY: Markdown = { text: '', lines: [], fences: [] };

/** The note's text on the page: one `div` per line, drawn from the source and never read back, except for what an
 * input method composed. The source is the only truth; every edit is ours, so nothing but plain text can get in. */
export class Editor {
  readonly root: HTMLElement;
  source = '';
  selection: Span = span(0, 0);
  private listener: Listener;
  private renders = true;
  private markdown = EMPTY;
  private shown = new Set<number>();
  private starts: number[] = [0];
  private drawn: Drawn[] = [];
  private backwards = false;
  private isStepping = false;
  private isDragging = false;
  private composing: Span | null = null;
  private pressed: string | null = null;
  private done: Step[] = [];
  private undone: Step[] = [];
  /** The next typed letter begins an undo step of its own. */
  private isBroken = true;
  private stop = new AbortController();

  constructor(root: HTMLElement, listener: Listener) {
    this.root = root;
    this.listener = listener;
    const on = (target: EventTarget, name: string, act: (e: never) => void) =>
      target.addEventListener(name, act as EventListener, { signal: this.stop.signal });
    on(root, 'beforeinput', (e: InputEvent) => this.input(e));
    on(root, 'keydown', (e: KeyboardEvent) => this.key(e));
    on(root, 'compositionstart', () => (this.composing = this.selection));
    on(root, 'compositionend', (e: CompositionEvent) => this.composed(e.data));
    on(root, 'mousedown', (e: MouseEvent) => this.press(e));
    on(root, 'click', () => this.release());
    on(document, 'mouseup', () => this.dropped());
    on(document, 'selectionchange', () => this.selected());
    on(window, 'focus', () => this.draw());
    on(window, 'blur', () => this.draw());
    on(root, 'focus', () => this.draw());
    on(root, 'blur', () => this.draw());
    on(root, 'copy', (e: ClipboardEvent) => this.copy(e));
    on(root, 'cut', (e: ClipboardEvent) => this.copy(e) && this.type(''));
    on(root, 'paste', (e: ClipboardEvent) => this.paste(e));
    on(root, 'dragstart', (e: DragEvent) => e.preventDefault());
    on(root, 'drop', (e: DragEvent) => this.drop(e));
  }
  destroy() {
    this.stop.abort();
  }
  /** Another text takes the place of this one, and its history goes. */
  load(source: string, caret: number) {
    this.source = source;
    const at = Math.min(caret, source.length);
    this.selection = span(at, at);
    [this.done, this.undone, this.isBroken, this.composing] = [[], [], true, null];
    this.redraw();
    this.tell();
  }
  setRenders(on: boolean) {
    if (on === this.renders) return;
    this.renders = on;
    this.redraw();
    this.tell();
  }
  focus() {
    this.root.focus({ preventScroll: true });
    this.place();
    this.draw();
  }
  /** The text's own height, which the window follows. */
  get height(): number {
    const last = this.root.lastElementChild;
    return last ? last.getBoundingClientRect().bottom - this.root.getBoundingClientRect().top : 0;
  }
  select(to: Span) {
    this.selection = to;
    this.draw();
    this.place();
    this.reveal();
    this.tell();
  }
  /** Where `range` stands, for marks that are drawn over the text. */
  domRange(range: Span): Range {
    const r = document.createRange();
    r.setStart(...this.point(range.start));
    r.setEnd(...this.point(range.end));
    return r;
  }

  // Edits

  perform(action: Action): boolean {
    if (!this.renders || this.composing) return false;
    const next = plan(this.markdown, action, this.selection);
    if (!next) return false;
    this.isBroken = true;
    this.replace(next.range, next.text, next.selection, false);
    this.isBroken = true;
    return true;
  }
  /** Puts plain text over the selection. */
  type(text: string, range = this.selection, isTyping = false) {
    const caret = range.start + text.length;
    this.replace(range, text, span(caret, caret), isTyping && text !== '\n');
  }
  private replace(range: Span, text: string, after: Span, typed: boolean) {
    const was = this.source.slice(range.start, range.end);
    if (was !== text) {
      const last = this.done.at(-1);
      const joins = typed && !this.isBroken && last?.typed && !was && last.range.start + last.now.length === range.start;
      if (joins) {
        last.now += text;
        last.after = after;
      } else {
        this.done.push({ range, was, now: text, before: this.selection, after, typed });
      }
      this.undone = [];
      this.isBroken = !typed;
    }
    this.change(apply(this.source, { range, text, selection: after }), after);
  }
  undo() {
    const step = this.done.pop();
    if (!step) return;
    this.undone.push(step);
    this.isBroken = true;
    this.change(apply(this.source, { range: span(step.range.start, step.range.start + step.now.length), text: step.was, selection: step.before }), step.before);
  }
  redo() {
    const step = this.undone.pop();
    if (!step) return;
    this.done.push(step);
    this.isBroken = true;
    this.change(apply(this.source, { range: step.range, text: step.now, selection: step.after }), step.after);
  }
  private change(source: string, selection: Span) {
    const isNew = source !== this.source;
    [this.source, this.selection, this.backwards] = [source, selection, false];
    this.redraw();
    this.place();
    if (isNew) this.listener.edited(source);
    this.reveal();
    this.tell();
  }
  private tell() {
    this.listener.moved(this.renders ? formatting(this.markdown, this.selection) : null, this.selection.start);
  }

  private input(e: InputEvent) {
    // The page is the input method's until it is through.
    if (this.composing || e.inputType === 'insertCompositionText') return;
    e.preventDefault();
    this.readSelection();
    const { selection } = this;
    const isCaret = selection.start === selection.end;
    if (e.inputType.startsWith('delete')) {
      if (e.inputType === 'deleteByDrag' || e.inputType === 'deleteByCut') return;
      const isBack = e.inputType.endsWith('Backward');
      if (e.inputType === 'deleteContentBackward' && this.perform({ do: 'deleteBackward' })) return;
      let range = selection;
      if (isCaret && e.inputType.startsWith('deleteContent')) range = this.letter(selection.start, isBack);
      else if (isCaret) {
        const target = e.getTargetRanges()[0];
        const at = target && [this.offset(target.startContainer, target.startOffset), this.offset(target.endContainer, target.endOffset)];
        if (at) range = span(Math.min(...at), Math.max(...at));
      }
      this.isBroken = true;
      return this.type('', range);
    }
    switch (e.inputType) {
      case 'insertParagraph':
      case 'insertLineBreak':
        if (!this.perform({ do: 'newline' })) this.type('\n');
        break;
      case 'insertText':
      case 'insertReplacementText': {
        const text = e.data ?? e.dataTransfer?.getData('text/plain') ?? '';
        if (text === ' ' && isCaret && this.perform({ do: 'typedSpace' })) return;
        this.type(text, selection, true);
      }
    }
  }
  /** One letter as a reader counts them, or one line break. */
  private letter(at: number, isBack: boolean): Span {
    const near = isBack ? this.source.slice(Math.max(0, at - 64), at) : this.source.slice(at, at + 64);
    const all = [...new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(near)];
    const length = (isBack ? all.at(-1) : all[0])?.segment.length ?? 0;
    return isBack ? span(at - length, at) : span(at, at + length);
  }
  private composed(text: string) {
    const range = this.composing ?? this.selection;
    this.composing = null;
    // What was composed changed the page behind our back.
    this.drawn = [];
    this.type(text, range, true);
    this.isBroken = true;
  }
  private copy(e: ClipboardEvent): boolean {
    this.readSelection();
    const { start, end } = this.selection;
    e.preventDefault();
    if (start === end) return false;
    e.clipboardData?.setData('text/plain', this.source.slice(start, end));
    return true;
  }
  private paste(e: ClipboardEvent) {
    e.preventDefault();
    const text = e.clipboardData?.getData('text/plain') ?? '';
    if (!text) return;
    this.readSelection();
    if (this.perform({ do: 'pasteUrl', url: text })) return;
    this.isBroken = true;
    this.type(text.replaceAll('\r\n', '\n'));
  }
  private drop(e: DragEvent) {
    e.preventDefault();
    const text = e.dataTransfer?.getData('text/plain');
    const at = document.caretPositionFromPoint?.(e.clientX, e.clientY);
    if (!text || !at || !this.root.contains(at.offsetNode)) return;
    const caret = this.offset(at.offsetNode, at.offset);
    this.type(text.replaceAll('\r\n', '\n'), span(caret, caret));
  }

  // Keys. The digits go by their key, since what Shift makes of them depends on the layout.

  private key(e: KeyboardEvent) {
    this.isStepping = (e.key === 'ArrowLeft' || e.key === 'ArrowRight') && !e.ctrlKey && !e.altKey && !e.shiftKey;
    if (e.isComposing || e.getModifierState('AltGraph')) return;
    if (e.key === 'Tab' && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      if (!this.perform({ do: e.shiftKey ? 'outdent' : 'indent' }) && !e.shiftKey) this.type('\t');
      return;
    }
    if (!e.ctrlKey) return;
    const key = e.key.toLowerCase();
    if (!e.altKey && (key === 'z' || (key === 'y' && !e.shiftKey))) {
      e.preventDefault();
      if (!e.repeat) (key === 'z' && !e.shiftKey ? this.undo() : this.redo());
      return;
    }
    const action = chord(e, key);
    if (!action || !this.renders) return;
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) this.perform(action);
  }

  // The mouse

  private press(e: MouseEvent) {
    if (e.button !== 0) return;
    const line = this.lineOf(e.target as Node);
    if (line && line.dataset.kind === 'task' && !line.dataset.shown) {
      const box = getComputedStyle(line, '::before');
      const [frame, slop] = [line.getBoundingClientRect(), 3];
      const [x, y] = [e.clientX - frame.left - parseFloat(box.left), e.clientY - frame.top - parseFloat(box.top)];
      if (x >= -slop && y >= -slop && x <= parseFloat(box.width) + slop && y <= parseFloat(box.height) + slop) {
        e.preventDefault();
        this.perform({ do: 'task', line: this.indexOf(line) });
        return;
      }
    }
    const link = (e.target as Element).closest?.<HTMLElement>('[data-url]');
    if (link) {
      e.preventDefault();
      const edge = this.edge(link, e.clientX, e.clientY);
      if (edge === null) this.pressed = link.dataset.url!;
      else {
        this.root.focus({ preventScroll: true });
        this.select(span(edge, edge));
      }
      return;
    }
    this.isDragging = true;
  }
  private release() {
    const url = this.pressed;
    this.pressed = null;
    if (url) this.listener.open(url);
  }
  private edge(link: HTMLElement, x: number, y: number): number | null {
    const parts = [...this.root.querySelectorAll<HTMLElement>(`[data-link='${link.dataset.link}']`)].filter((p) => p.parentElement === link.parentElement);
    const box = (part: HTMLElement, at: 'first' | 'last') => {
      const text = part.firstChild as Text;
      const r = document.createRange();
      r.setStart(text, at === 'first' ? 0 : text.length - 1);
      r.setEnd(text, at === 'first' ? 1 : text.length);
      return r.getBoundingClientRect();
    };
    const [first, last] = [parts[0]!, parts.at(-1)!];
    const [a, b] = [box(first, 'first'), box(last, 'last')];
    if (y >= a.top && y <= a.bottom && x <= a.left + a.width * LINK_EDGE) return this.offset(first.firstChild!, 0);
    if (y >= b.top && y <= b.bottom && x >= b.right - b.width * LINK_EDGE) return this.offset(last.firstChild!, (last.firstChild as Text).length);
    return null;
  }
  private dropped() {
    if (!this.isDragging) return;
    this.isDragging = false;
    // Not before now: lines that changed under the pointer would move the text it is on.
    setTimeout(() => this.selected());
  }

  // The selection

  private get isFocused() {
    return document.activeElement === this.root && document.hasFocus();
  }
  private readSelection(): boolean {
    const s = getSelection();
    if (!s?.anchorNode || !s.focusNode || !this.root.contains(s.anchorNode) || !this.root.contains(s.focusNode)) return false;
    const [anchor, focus] = [this.offset(s.anchorNode, s.anchorOffset), this.offset(s.focusNode, s.focusOffset)];
    this.backwards = focus < anchor;
    this.selection = span(Math.min(anchor, focus), Math.max(anchor, focus));
    return true;
  }
  private selected() {
    if (this.composing) return;
    const before = this.selection;
    if (!this.readSelection()) return;
    const now = this.selection;
    const stepped = this.isStepping;
    this.isStepping = false;
    if (now.start !== before.start || now.end !== before.end) this.isBroken = true;
    if (this.isDragging) return;
    let rests = now;
    if (now.start === now.end && this.renders) {
      // What the caret's new line hides counts as it will be drawn.
      const shown = revealed(this.markdown, now, this.isFocused);
      const at = restingCaret(this.markdown, now.start, before.start, stepped, shown);
      rests = span(at, at);
    }
    this.selection = rests;
    if (this.draw() || rests.start !== now.start) this.place();
    this.tell();
  }
  /** Puts the page's selection where ours is. */
  private place() {
    const s = getSelection();
    if (!s || document.activeElement !== this.root) return;
    const [a, b] = [this.point(this.selection.start), this.point(this.selection.end)];
    const [from, to] = this.backwards ? [b, a] : [a, b];
    if (s.anchorNode === from[0] && s.anchorOffset === from[1] && s.focusNode === to[0] && s.focusOffset === to[1]) return;
    s.setBaseAndExtent(...from, ...to);
  }
  private reveal() {
    const scroller = this.root.closest<HTMLElement>('.scroller');
    if (!scroller) return;
    const line = this.root.children[this.lineIndex(this.selection.end)];
    const caret = this.domRange(span(this.selection.end, this.selection.end)).getClientRects()[0] ?? line?.getBoundingClientRect();
    if (!caret) return;
    const view = scroller.getBoundingClientRect();
    if (caret.bottom > view.bottom) scroller.scrollTop += caret.bottom - view.bottom + 4;
    else if (caret.top < view.top) scroller.scrollTop -= view.top - caret.top + 4;
  }
  private lineOf(node: Node): HTMLElement | null {
    const element = node instanceof Element ? node : node.parentElement;
    return element?.closest<HTMLElement>('.line') ?? null;
  }
  private indexOf(line: Element) {
    return Array.prototype.indexOf.call(this.root.children, line);
  }
  private offset(node: Node, at: number): number {
    const line = node === this.root ? null : this.lineOf(node);
    if (!line) return this.starts[at] ?? this.source.length;
    const r = document.createRange();
    r.setStart(line, 0);
    r.setEnd(node, at);
    return Math.min(this.starts[this.indexOf(line)]! + r.toString().length, this.source.length);
  }
  private lineIndex(offset: number): number {
    let [low, high] = [0, this.starts.length - 1];
    while (low < high) {
      const middle = (low + high + 1) >> 1;
      if (this.starts[middle]! <= offset) low = middle;
      else high = middle - 1;
    }
    return low;
  }
  private point(offset: number): [Node, number] {
    const index = this.lineIndex(offset);
    const line = this.root.children[index];
    if (!line) return [this.root, 0];
    let rest = offset - this.starts[index]!;
    let found: [Node, number] | null = null;
    for (const piece of line.children) {
      const text = piece.firstChild;
      if (!(text instanceof Text)) continue;
      if (rest <= text.length) {
        // In hidden syntax a caret would be as small as that is.
        if (!piece.classList.contains('hidden')) return [text, rest];
        found ??= [text, rest];
      }
      rest -= text.length;
      if (rest < 0) break;
    }
    return found ?? [line, 0];
  }

  // Drawing

  private redraw() {
    this.markdown = this.renders ? parse(this.source) : EMPTY;
    this.starts = [0];
    for (const m of this.source.matchAll(/\r\n|[\n\r\u0085\u2028\u2029]/g)) this.starts.push(m.index + m[0].length);
    this.draw();
  }
  /** Draws again the lines that look different now. Says whether there were any. */
  private draw(): boolean {
    if (this.composing) return false;
    this.shown = this.renders ? revealed(this.markdown, this.selection, this.isFocused) : new Set();
    const looks = this.starts.map((start, i) => {
      const text = this.source.slice(start, this.starts[i + 1] ?? this.source.length).replace(BREAK, '');
      return this.renders ? this.look(i, text) : { pieces: text ? [{ text, look: [] }] : [], data: {}, style: '' };
    });
    const keys = looks.map((l) => JSON.stringify(l));
    if (this.drawn.length === 0) this.root.replaceChildren();
    let [head, tail] = [0, 0];
    const most = Math.min(keys.length, this.drawn.length);
    while (head < most && keys[head] === this.drawn[head]!.key) head++;
    while (tail < most - head && keys[keys.length - 1 - tail] === this.drawn[this.drawn.length - 1 - tail]!.key) tail++;
    const next = looks.slice(head, looks.length - tail).map((l, i) => ({ key: keys[head + i]!, element: build(l) }));
    const gone = this.drawn.slice(head, this.drawn.length - tail);
    const after = this.drawn[this.drawn.length - tail]?.element ?? null;
    // Lines that only changed keep their place, so the page never gets shorter in between.
    next.forEach((n, i) => (gone[i] ? gone[i].element.replaceWith(n.element) : this.root.insertBefore(n.element, after)));
    gone.slice(next.length).forEach((g) => g.element.remove());
    this.drawn = [...this.drawn.slice(0, head), ...next, ...this.drawn.slice(this.drawn.length - tail)];
    this.root.toggleAttribute('data-empty', !this.source);
    return next.length > 0 || gone.length > 0;
  }
  private look(index: number, text: string) {
    const line = this.markdown.lines[index];
    const start = this.starts[index]!;
    if (!line) return { pieces: [] as Piece[], data: {} as Record<string, string>, style: '' };
    const isShown = this.shown.has(index);
    const data: Record<string, string> = { kind: line.kind };
    if (isShown) data.shown = 'true';
    let style = '';
    const marks: { at: Span; look: string; url?: string; id?: number }[] = [];
    const syntax = isShown ? 'syntax' : 'hidden';
    if (line.kind === 'heading') {
      data.level = String(Math.min(line.n, 3));
      if (index === 0) data.first = 'true';
    }
    if (isList(line)) {
      const showsMarker = !hidesMarker(line, isShown);
      const isEmpty = line.content.start === line.content.end;
      if (line.marker) marks.push({ at: line.marker, look: showsMarker ? 'marker' : isEmpty ? 'clear' : 'hidden' });
      if (line.kind === 'task' && line.n) marks.push({ at: line.content, look: 'checked' });
      style = `--level:${line.level}`;
      if ((showsMarker || isEmpty) && line.marker) style += `;--hang:${width(this.source.slice(line.marker.start, line.marker.end))}px`;
      if (showsMarker) data.raw = 'true';
      else if (line.kind === 'ordered') data.label = this.source.slice(line.marker!.start, line.marker!.end).trim();
      else if (line.kind === 'task' && line.n) data.checked = 'true';
    } else if (line.kind === 'quote') {
      style = `--depth:${line.n}`;
      if (line.marker) {
        marks.push({ at: line.marker, look: syntax });
        if (isShown) style += `;--hang:${width(this.source.slice(line.marker.start, line.marker.end))}px`;
      }
      marks.push({ at: line.content, look: 'quoted' });
    } else if (isFenced(line)) {
      const block = this.markdown.fences.find(([a, b]) => a <= index && index <= b);
      if (block?.[0] === index) data.top = 'true';
      if (block?.[1] === index) data.bottom = 'true';
      if (line.language) data.language = line.language;
    } else if (line.marker) marks.push({ at: line.marker, look: syntax });
    this.inlineMarks(line, isShown).forEach((m) => marks.push(m));

    const end = start + text.length;
    const cuts = new Set([start, end]);
    for (const m of marks) [m.at.start, m.at.end].forEach((c) => c > start && c < end && cuts.add(c));
    const at = [...cuts].sort((a, b) => a - b);
    const pieces: Piece[] = [];
    for (let i = 0; i + 1 < at.length; i++) {
      const over = marks.filter((m) => m.at.start <= at[i]! && m.at.end >= at[i + 1]! && m.at.start < m.at.end);
      const link = over.find((m) => m.url);
      const piece: Piece & { id?: number } = { text: this.source.slice(at[i], at[i + 1]), look: [...new Set(over.map((m) => m.look))] };
      if (link && !piece.look.includes('hidden')) [piece.url, piece.id] = [link.url, link.id];
      pieces.push(piece);
    }
    return { pieces, data, style };
  }
  private inlineMarks(line: Line, isShown: boolean) {
    const all: { at: Span; look: string; url?: string; id?: number }[] = [];
    inlines(this.markdown, line).forEach((i, id) => {
      const at = i.kind === 'autolink' ? i.range : i.content;
      if (i.kind === 'link' || i.kind === 'autolink') {
        const url = i.destination ?? this.source.slice(i.range.start, i.range.end);
        // Shown raw, it is text to edit and not to open.
        if (isShown) all.push({ at, look: 'link' });
        else if (OPENABLE.test(url)) all.push({ at, look: 'link', url, id });
      } else {
        const looks = { strong: ['strong'], emphasis: ['emphasis'], strongEmphasis: ['strong', 'emphasis'], strikethrough: ['struck'], code: ['mono'] }[i.kind];
        looks.forEach((look) => all.push({ at: look === 'struck' || look === 'mono' ? at : i.range, look }));
      }
      i.markers.forEach((m) => all.push({ at: m, look: isShown ? (i.kind === 'code' ? 'syntax-mono' : 'syntax') : 'hidden' }));
    });
    return all;
  }
}

function build({ pieces, data, style }: { pieces: (Piece & { id?: number })[]; data: Record<string, string>; style: string }): HTMLElement {
  const line = document.createElement('div');
  line.className = 'line';
  Object.assign(line.dataset, data);
  if (style) line.style.cssText = style;
  for (const p of pieces) {
    const piece = document.createElement('span');
    piece.className = p.look.join(' ');
    if (p.url) [piece.dataset.url, piece.dataset.link] = [p.url, String(p.id)];
    piece.textContent = p.text;
    line.append(piece);
  }
  if (!pieces.length) line.append(document.createElement('br'));
  return line;
}

const widths = new Map<string, number>();
let pen: CanvasRenderingContext2D | null = null;
/** How wide a marker is in the note's type, so that it hangs left of what it marks. */
function width(marker: string): number {
  let w = widths.get(marker);
  if (w === undefined) {
    pen ??= document.createElement('canvas').getContext('2d')!;
    pen.font = "15px 'Inter Variable', 'Segoe UI Variable', 'Segoe UI', sans-serif";
    w = Math.round(pen.measureText(marker.replaceAll('\t', '    ')).width * 100) / 100;
    widths.set(marker, w);
  }
  return w;
}

function chord(e: KeyboardEvent, key: string): Action | null {
  if (e.altKey) {
    if (e.shiftKey) return null;
    if (key === 'c') return { do: 'codeBlock' };
    const level = { 48: 0, 49: 1, 50: 2, 51: 3 }[e.keyCode];
    return level === undefined ? null : { do: 'heading', level };
  }
  if (e.shiftKey) {
    if (key === 'x') return { do: 'inline', style: 'strikethrough' };
    if (key === 'b') return { do: 'quote' };
    const style = ({ 55: 'ordered', 56: 'bullet', 57: 'task' } as const)[e.keyCode as 55];
    return style ? { do: 'list', style } : null;
  }
  switch (key) {
    case 'b': return { do: 'inline', style: 'bold' };
    case 'i': return { do: 'inline', style: 'italic' };
    case 'e': return { do: 'inline', style: 'code' };
    case 'k': return { do: 'link' };
    default: return null;
  }
}
