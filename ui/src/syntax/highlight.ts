import { embedded, languageNamed, type Grammar, type Option } from './grammar.ts';
import { diff, markup, stylesheet } from './structured.ts';

export type Kind = 'keyword' | 'string' | 'number' | 'comment' | 'type' | 'function' | 'constant' | 'attribute' | 'property' | 'inserted' | 'deleted';
export interface Token {
  start: number;
  end: number;
  kind: Kind;
}
/** The colours change with every piece of a reply that streams, so a huge block stays plain. */
export const SIZE_LIMIT = 40_000;

export function tokens(code: string, language: string | null | undefined): Token[] {
  const found = languageNamed(language);
  if (!found || code.length > SIZE_LIMIT) return [];
  if (found === 'markup') return markup(code, { script: (inner) => new Lexer(inner, embedded.script).run(), style: stylesheet });
  if (found === 'stylesheet') return stylesheet(code);
  return found === 'diff' ? diff(code) : new Lexer(code, found).run();
}

/** One UTF-16 unit, or '' outside the text. */
type Unit = string;
export const isSpace = (c: Unit): boolean => c === ' ' || c === '\t' || c === '\r';
export const isDigit = (c: Unit) => c >= '0' && c <= '9';
export const isUpper = (c: Unit) => c >= 'A' && c <= 'Z';
export const isLetter = (c: Unit) => isUpper(c) || (c >= 'a' && c <= 'z') || c >= '\x80';
export const isIdentStart = (c: Unit) => isLetter(c) || c === '_';
export const isIdentPart = (c: Unit) => isIdentStart(c) || isDigit(c);
export const isQuote = (c: Unit) => c === '"' || c === "'";

const COMMANDS = new Set(['if', 'then', 'else', 'elif', 'do', 'while', 'until', 'time', 'sudo']);
const MODIFIERS = new Set(['export', 'declare', 'pub']);

class Lexer {
  private readonly tokens: Token[] = [];
  private index = 0;
  private lineHasToken = false;
  private previousWord: string | null = null;
  private readonly code: string;
  private readonly grammar: Grammar;

  constructor(code: string, grammar: Grammar) {
    this.code = code;
    this.grammar = grammar;
  }
  run(): Token[] {
    while (this.index < this.code.length) {
      const c = this.at(this.index);
      if (c === '\n') {
        this.index += 1;
        this.lineHasToken = false;
        this.previousWord = null;
      } else if (isSpace(c)) {
        this.index += 1;
      } else {
        const before = this.previousWord;
        this.previousWord = null;
        this.scanToken(before);
        this.lineHasToken = true;
      }
    }
    return this.tokens;
  }
  private has(option: Option) {
    return this.grammar.options.has(option);
  }
  private at(position: number): Unit {
    return this.code.charAt(position);
  }
  private emit(start: number, kind: Kind, end = this.index) {
    if (end > start) this.tokens.push({ start, end, kind });
  }
  /** Stands on the first unit at or after `position` that isn't one of these. */
  private past(position: number, is: (c: Unit) => boolean) {
    while (position < this.code.length && is(this.at(position))) position += 1;
    return position;
  }
  private scanToken(previous: string | null) {
    const c = this.at(this.index);
    if (!this.lineHasToken && this.grammar.lineKeys && this.scanLineKey()) return;
    if (this.scanComment()) return;
    if (this.has('lifetimes') && c === "'" && this.scanLifetime()) return;
    if (this.scanString(0)) return;
    if (isDigit(c) || (c === '.' && this.startsNumberAfterDot())) this.scanNumber();
    else if (this.isStart(c)) this.scanWord(previous);
    else if (c === '@' && this.has('decorators') && this.scanDecorator()) return;
    else if (c === '#' && this.has('directives') && this.scanDirective()) return;
    else if (c === '$' && this.has('dollarVariables') && this.scanVariable()) return;
    else if (c === '-' && this.has('shell') && this.scanFlag()) return;
    else this.index += 1;
  }
  private readonly isStart = (c: Unit) => isIdentStart(c) || (c === '$' && !this.has('dollarVariables'));
  private readonly isPart = (c: Unit) => isIdentPart(c) || (c === '$' && !this.has('dollarVariables'));
  private startsNumberAfterDot() {
    if (!isDigit(this.at(this.index + 1))) return false;
    const before = this.at(this.index - 1);
    return !before || (!this.isPart(before) && before !== ')' && before !== ']');
  }

  // ---- Comments and strings

  private scanComment(): boolean {
    const start = this.index;
    const block = this.grammar.blockComment;
    if (block && this.code.startsWith(block[0], start)) {
      const close = this.code.indexOf(block[1], start + block[0].length);
      this.index = close < 0 ? this.code.length : close + block[1].length;
      this.emit(start, 'comment');
      return true;
    }
    for (const opener of this.grammar.lineComments) {
      if (!this.code.startsWith(opener, start)) continue;
      const before = this.at(start - 1);
      if (opener.length === 1 && before && !isSpace(before) && !'\n;(|&'.includes(before)) continue;
      this.index = this.past(start, (c) => c !== '\n');
      this.emit(start, 'comment');
      return true;
    }
    return false;
  }
  private scanLifetime(): boolean {
    const start = this.index;
    if (!isIdentStart(this.at(start + 1))) return false;
    const end = this.past(start + 2, isIdentPart);
    if (this.at(end) === "'") return false;
    this.index = end;
    this.emit(start, 'attribute');
    return true;
  }
  private scanString(prefix: number): boolean {
    const start = this.index;
    const rule = this.grammar.strings.find((r) => this.code.startsWith(r.delimiter, start + prefix));
    if (!rule) return false;
    const mark = rule.delimiter;
    this.index = start + prefix + mark.length;
    while (this.index < this.code.length) {
      const c = this.at(this.index);
      if (!rule.raw && c === '\\') {
        this.index += 2;
      } else if (this.code.startsWith(mark, this.index)) {
        this.index += mark.length;
        if (!rule.doubling || !this.code.startsWith(mark, this.index)) break;
        this.index += mark.length;
      } else if (c === '\n' && !rule.multiline) {
        break;
      } else {
        this.index += 1;
      }
    }
    this.index = Math.min(this.index, this.code.length);
    const isKey = this.has('keyedStrings') && this.at(this.past(this.index, isSpace)) === ':';
    this.emit(start, isKey ? 'property' : 'string');
    return true;
  }

  // ---- Numbers and words

  private scanNumber() {
    const start = this.index;
    const isHex = this.at(start) === '0' && /[xbo]/i.test(this.at(start + 1));
    let seenDot = this.at(start) === '.';
    this.index += 1;
    while (this.index < this.code.length) {
      const c = this.at(this.index);
      if (this.isPart(c)) {
        this.index += 1;
        const sign = this.at(this.index);
        if (!isHex && /e/i.test(c) && (sign === '-' || sign === '+') && isDigit(this.at(this.index + 1))) this.index += 1;
      } else if (c === '.' && !isHex && !seenDot && isDigit(this.at(this.index + 1))) {
        seenDot = true;
        this.index += 1;
      } else {
        break;
      }
    }
    this.emit(start, 'number');
  }
  private scanWord(previous: string | null) {
    const start = this.index;
    this.index = this.past(start + 1, this.isPart);
    let word = this.code.slice(start, this.index);
    if (this.has('stringPrefixes') && /^[rbuf]{1,2}$/i.test(word) && isQuote(this.at(this.index))) {
      this.index = start;
      if (this.scanString(word.length)) return;
      this.index = start + word.length;
    }
    if (this.has('caseInsensitive')) word = word.toLowerCase();
    const afterDot = this.at(start - 1) === '.' && this.at(start - 2) !== '.';
    const kind = this.has('shell') ? this.shellWord(word, start, previous) : this.word(word, start, afterDot, previous);
    if (kind) this.emit(start, kind);
    this.previousWord = word;
  }
  private word(word: string, start: number, afterDot: boolean, previous: string | null): Kind | null {
    const g = this.grammar;
    if (!afterDot) {
      if (g.keywords.has(word)) return 'keyword';
      const startsStatement = !this.lineHasToken || (previous !== null && MODIFIERS.has(previous));
      if (g.softKeywords.has(word) && startsStatement && this.operandFollows()) return 'keyword';
      if (previous !== null && g.functionIntroducers.has(previous)) return 'function';
      if (previous !== null && g.typeIntroducers.has(previous)) return 'type';
      if (g.constants.has(word)) return 'constant';
      if (g.types.has(word)) return 'type';
    }
    const isType = isUpper(this.at(start)) && this.has('capitalizedTypes');
    if (!this.has('plainCalls') && this.isCall()) return isType ? 'type' : 'function';
    if (this.has('upperConstants') && /^[A-Z\d_]{2,}$/.test(this.code.slice(start, this.index))) return 'constant';
    return isType ? 'type' : null;
  }
  private operandFollows() {
    const next = this.at(this.past(this.index, isSpace));
    return isIdentPart(next) || isQuote(next) || (next !== '' && '[{-'.includes(next));
  }
  private isCall() {
    const position = this.past(this.index, isSpace);
    const next = this.at(position);
    if (next === '(') return true;
    return this.has('macros') && next === '!' && /[([{]/.test(this.at(position + 1));
  }

  // ---- Sigils

  private scanDecorator(): boolean {
    const start = this.index;
    if (!isIdentStart(this.at(start + 1))) return false;
    this.index = this.past(start + 1, (c) => isIdentPart(c) || c === '.');
    this.emit(start, 'attribute');
    return true;
  }
  private scanDirective(): boolean {
    const start = this.index;
    const from = start + (this.at(start + 1) === '!' ? 2 : 1);
    if (this.at(from) === '[') {
      let depth = 0;
      this.index = from;
      while (this.index < this.code.length) {
        const c = this.at(this.index);
        if (c === '[') depth += 1;
        if (c === ']') depth -= 1;
        this.index += 1;
        if (depth === 0) break;
      }
      this.emit(start, 'attribute');
      return true;
    }
    if (!isLetter(this.at(from))) return false;
    this.index = this.past(from, isIdentPart);
    this.emit(start, 'attribute');
    if (!/^#(include|import)$/.test(this.code.slice(start, this.index))) return true;
    const header = (this.index = this.past(this.index, isSpace));
    if (this.at(header) !== '<') return true;
    this.index = Math.min(this.past(header, (c) => c !== '>' && c !== '\n') + 1, this.code.length);
    this.emit(header, 'string');
    return true;
  }
  private scanVariable(): boolean {
    const start = this.index;
    const next = this.at(start + 1);
    if (next === '{') this.index = Math.min(this.past(start + 2, (c) => c !== '}' && c !== '\n') + 1, this.code.length);
    else if (isIdentStart(next)) this.index = this.past(start + 1, isIdentPart);
    else if (next && (isDigit(next) || '@*#?$!-'.includes(next))) this.index += 2;
    else return false;
    this.emit(start, 'property');
    return true;
  }

  // ---- Shell

  private isCommand(start: number, previous: string | null) {
    if (previous !== null && COMMANDS.has(previous)) return true;
    let position = start - 1;
    while (isSpace(this.at(position))) position -= 1;
    const before = this.at(position);
    if (before === '$') return ['', '\n'].includes(this.at(position - 1));
    return !before || '\n;|&('.includes(before);
  }
  private shellWord(word: string, start: number, previous: string | null): Kind | null {
    if (this.grammar.keywords.has(word)) return 'keyword';
    if (!this.isCommand(start, previous)) return null;
    return this.at(this.index) === '=' ? 'property' : 'function';
  }
  private scanFlag(): boolean {
    const start = this.index;
    const [before, next] = [this.at(start - 1), this.at(start + 1)];
    if (!(isSpace(before) || before === '\n') || !(isLetter(next) || next === '-')) return false;
    this.index = this.past(start, (c) => isIdentPart(c) || c === '-');
    this.emit(start, 'attribute');
    return true;
  }

  // ---- Keys

  private scanLineKey(): boolean {
    const separator = this.grammar.lineKeys!;
    let start = this.index;
    if (separator === ':') {
      while (this.at(start) === '-' && isSpace(this.at(start + 1))) start = this.past(start + 2, isSpace);
    } else if (this.at(start) === '[') {
      this.index = this.past(start, (c) => c !== '\n');
      this.emit(start, 'type');
      return true;
    }
    const quote = this.at(start);
    let end = isQuote(quote)
      ? this.past(start + 1, (c) => c !== quote && c !== '\n') + 1
      : this.past(start, (c) => c !== separator && c !== '\n' && c !== '#');
    end = Math.min(end, this.code.length);
    while (end > start && isSpace(this.at(end - 1))) end -= 1;
    const mark = this.past(end, isSpace);
    if (end <= start || this.at(mark) !== separator) return false;
    const after = this.at(mark + 1);
    if (separator === ':' && after && !isSpace(after) && after !== '\n') return false;
    this.emit(start, 'property', end);
    this.index = mark + 1;
    return true;
  }
}
