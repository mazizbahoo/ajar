import { Lexer, type Token, type Tokens } from 'marked';
import { safeLink, unescaped } from '../markdown/model.ts';
import { pieces, typeset } from './maths.ts';

/** What stands in a line. A formula and its place count as one character. */
export type Span =
  | { t: 'text'; text: string }
  | { t: 'code'; text: string }
  | { t: 'break' }
  | { t: 'strong' | 'em' | 'del'; inside: Span[] }
  | { t: 'link'; url: string; inside: Span[] }
  | { t: 'math'; tex: string; display: boolean; source: string };

/** Maths waits out the Markdown as private characters that no rule of it touches. */
const FIRST = 0xe000;
const LAST = 0xf8ff;

export function inline(source: string): Span[] {
  const kept: Span[] = [];
  const masked = pieces(source).map((p) => {
    if (p.t === 'text') return p.text;
    const key = FIRST + kept.length;
    if (key > LAST) return p.source;
    kept.push(p.t === 'math' && typeset(p.tex) !== null ? p : { t: 'text', text: p.source });
    return String.fromCharCode(key);
  });
  return merged(spansOf(new Lexer({ gfm: true }).inlineTokens(masked.join('')), kept));
}
function textSpans(text: string, kept: Span[]): Span[] {
  const all: Span[] = [];
  for (const part of text.split(/([\ue000-\uf8ff])/)) {
    const held = part.length === 1 ? kept[part.charCodeAt(0) - FIRST] : undefined;
    if (part) all.push(held ?? { t: 'text', text: part });
  }
  return all;
}
function spansOf(tokens: Token[], kept: Span[]): Span[] {
  return tokens.flatMap((token): Span[] => {
    const t = token as Tokens.Generic;
    const inside = () => (t.tokens ? spansOf(t.tokens, kept) : textSpans(unescaped(t.text ?? t.raw), kept));
    switch (t.type) {
      case 'strong':
      case 'em':
      case 'del':
        return [{ t: t.type, inside: merged(inside()) }];
      case 'codespan':
        return [{ t: 'code', text: t.text }];
      case 'br':
        return [{ t: 'break' }];
      case 'link':
        return safeLink(t.href) ? [{ t: 'link', url: t.href, inside: merged(inside()) }] : inside();
      // The page never loads what a reply points at, so a picture is its words.
      case 'image':
        return textSpans(t.text, kept);
      case 'html':
        return textSpans(t.raw, kept);
      default:
        return inside();
    }
  });
}
function merged(spans: Span[]): Span[] {
  const all: Span[] = [];
  for (const s of spans) {
    const last = all.at(-1);
    if (s.t === 'text' && last?.t === 'text') all[all.length - 1] = { t: 'text', text: last.text + s.text };
    else all.push(s);
  }
  return all;
}
export function plainOf(spans: Span[]): string {
  return spans.map((s) => (s.t === 'math' ? '\ufffc' : s.t === 'break' ? '\n' : 'inside' in s ? plainOf(s.inside) : s.text)).join('');
}
