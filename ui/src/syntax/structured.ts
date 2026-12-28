import { isDigit, isIdentPart, isIdentStart, isLetter, isQuote, isSpace, type Kind, type Token } from './highlight.ts';

type Lex = (code: string) => Token[];

/** What both readers here share: a place in the text and what was found up to it. */
class Reader {
  readonly tokens: Token[] = [];
  index = 0;
  readonly code: string;
  constructor(code: string) {
    this.code = code;
  }
  get isDone() {
    return this.index >= this.code.length;
  }
  at(position = this.index) {
    return this.code.charAt(position);
  }
  /** Ahead over whatever is one of these. */
  skip(is: (c: string) => boolean) {
    while (!this.isDone && is(this.at())) this.index += 1;
  }
  step(n = 1) {
    this.index = Math.min(this.index + n, this.code.length);
  }
  /** Up to and with the next `end`, or all that is left. */
  until(end: string) {
    const found = this.code.indexOf(end, this.index);
    this.index = found < 0 ? this.code.length : found + end.length;
  }
  emit(start: number, kind: Kind) {
    if (this.index > start) this.tokens.push({ start, end: this.index, kind });
  }
}

export function markup(code: string, inner: { script: Lex; style: Lex }): Token[] {
  const r = new Reader(code);
  while (!r.isDone) {
    const start = r.index;
    if (r.at() === '<') angle(r, start, inner);
    else if (r.at() === '&') {
      r.step();
      r.skip((c) => isIdentPart(c) || c === '#');
      if (r.at() === ';' && r.index - start > 1) {
        r.step();
        r.emit(start, 'constant');
      } else {
        r.index = start + 1;
      }
    } else r.step();
  }
  return r.tokens;
}
function angle(r: Reader, start: number, inner: { script: Lex; style: Lex }) {
  const close = (end: string, kind: Kind) => {
    r.until(end);
    r.emit(start, kind);
  };
  if (r.code.startsWith('<!--', start)) return close('-->', 'comment');
  if (r.code.startsWith('<![CDATA[', start)) return close(']]>', 'string');
  if (/[!?]/.test(r.at(start + 1))) return close('>', 'attribute');
  const isClosing = r.at(start + 1) === '/';
  const name = start + (isClosing ? 2 : 1);
  if (!isLetter(r.at(name))) return r.step();
  r.index = name;
  r.skip((c) => isIdentPart(c) || '-:.'.includes(c));
  const tag = r.code.slice(name, r.index).toLowerCase();
  r.emit(start, 'keyword');
  attributes(r);
  if (isClosing || (tag !== 'script' && tag !== 'style')) return;
  const from = r.index;
  const end = r.code.indexOf(`</${tag}`, from);
  r.index = end < 0 ? r.code.length : end;
  for (const t of inner[tag](r.code.slice(from, r.index))) r.tokens.push({ ...t, start: t.start + from, end: t.end + from });
}
function attributes(r: Reader) {
  while (!r.isDone) {
    const [c, start] = [r.at(), r.index];
    if (c === '>' || (c === '/' && r.at(start + 1) === '>')) {
      r.step(c === '>' ? 1 : 2);
      return r.emit(start, 'keyword');
    }
    if (c === '<') return;
    if (isQuote(c)) {
      r.step();
      r.until(c);
      r.emit(start, 'string');
    } else if (c === '=') {
      r.step();
      r.skip(isSpace);
      const value = r.index;
      r.skip((c) => !isSpace(c) && c !== '\n' && c !== '>' && !isQuote(c));
      r.emit(value, 'string');
    } else if (isSpace(c) || c === '\n') {
      r.step();
    } else {
      r.skip((c) => !isSpace(c) && !'\n=/>"\'<'.includes(c));
      if (r.index === start) r.step();
      r.emit(start, 'property');
    }
  }
}

export function stylesheet(code: string): Token[] {
  const r = new Reader(code);
  let statement: 'pending' | 'selector' | 'declaration' = 'pending';
  let depth = 0;
  const isName = (c: string) => isIdentPart(c) || c === '-';
  const named = (start: number, kind: Kind, skipped = 1) => {
    r.step(skipped);
    r.skip(isName);
    r.emit(start, kind);
  };
  const classify = () => {
    let inside = 0;
    for (let i = r.index; i < code.length; i += 1) {
      const c = code[i]!;
      if (c === '(') inside += 1;
      if (c === ')') inside = Math.max(inside - 1, 0);
      if (inside === 0 && c === '{') return 'selector';
      if (inside === 0 && (c === ';' || c === '}')) return 'declaration';
    }
    return 'declaration';
  };
  const identifier = (start: number) => {
    r.skip(isName);
    const word = code.slice(start, r.index);
    let position = r.index;
    while (isSpace(r.at(position))) position += 1;
    const next = r.at(position);
    if (next === '(') {
      r.emit(start, 'function');
      const first = r.at(position + 1);
      if (word.toLowerCase() === 'url' && first && !isQuote(first)) {
        r.index = position + 1;
        r.skip((c) => c !== ')');
      }
    } else if (next === ':' && statement === 'declaration' && r.at(position + 1) !== ':') {
      r.emit(start, 'property');
    } else if (statement === 'selector' && depth === 0) {
      r.emit(start, 'keyword');
    }
  };
  while (!r.isDone) {
    const [c, start] = [r.at(), r.index];
    const next = r.at(start + 1);
    if (c === '\n' || isSpace(c)) {
      r.step();
      continue;
    }
    if (statement === 'pending') statement = classify();
    if (c === '/' && next === '*') {
      r.step(2);
      r.until('*/');
      r.emit(start, 'comment');
    } else if (c === '/' && next === '/') {
      r.skip((c) => c !== '\n');
      r.emit(start, 'comment');
    } else if (isQuote(c)) {
      r.step();
      while (!r.isDone && r.at() !== c && r.at() !== '\n') r.step(r.at() === '\\' ? 2 : 1);
      r.step();
      r.emit(start, 'string');
    } else if ('{;}'.includes(c)) {
      r.step();
      statement = 'pending';
      depth = 0;
    } else if (c === '(' || c === ')') {
      r.step();
      depth = Math.max(depth + (c === '(' ? 1 : -1), 0);
    } else if (c === '@' || c === '!') {
      named(start, 'keyword');
    } else if (c === '#') {
      r.step();
      r.skip(isName);
      const isColour = statement === 'declaration' && /^#([\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})$/i.test(code.slice(start, r.index));
      r.emit(start, isColour ? 'number' : 'type');
    } else if (isDigit(c) || (c === '.' && isDigit(next))) {
      r.skip((c) => isDigit(c) || c === '.');
      r.skip((c) => isLetter(c) || c === '%');
      r.emit(start, 'number');
    } else if (c === '.' && statement === 'selector') {
      named(start, 'type');
    } else if (c === ':' && statement === 'selector' && depth === 0) {
      r.skip((c) => c === ':');
      named(start, 'attribute', 0);
    } else if (c === '$') {
      named(start, 'property');
    } else if (isIdentStart(c) || (c === '-' && (isIdentStart(next) || next === '-'))) {
      identifier(start);
    } else {
      r.step();
    }
  }
  return r.tokens;
}

export function diff(code: string): Token[] {
  const all: Token[] = [];
  let start = 0;
  for (const line of code.split('\n')) {
    const kind = /^(\+\+\+|---|diff|index)/.test(line) ? 'comment' : line.startsWith('@@') ? 'type' : ({ '+': 'inserted', '-': 'deleted' } as const)[line[0] ?? ''];
    if (kind) all.push({ start, end: start + line.length, kind });
    start += line.length + 1;
  }
  return all;
}
