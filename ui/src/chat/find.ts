import { plainOf, type Span } from './inline.ts';

/** Every place of `query` in a text, whatever its capitals and accents, none over another. */
export function matches(text: string, query: string): [number, number][] {
  const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  const wanted = fold(query);
  if (!wanted) return [];
  let folded = '';
  // Where in the text each folded character came from.
  const from: number[] = [];
  for (let i = 0; i < text.length; ) {
    const c = String.fromCodePoint(text.codePointAt(i)!);
    const plain = fold(c);
    for (let k = 0; k < plain.length; k += 1) from.push(i);
    folded += plain;
    i += c.length;
  }
  from.push(text.length);
  const all: [number, number][] = [];
  for (let at = folded.indexOf(wanted); at >= 0; at = folded.indexOf(wanted, at + wanted.length)) {
    all.push([from[at]!, from[at + wanted.length]!]);
  }
  return all;
}

export interface Anchor {
  /** Characters into the drawn text. */
  offset: number;
  number: number;
  url: string;
}
const keyOf = (url: string) => url.toLowerCase().replace(/\/+$/, '');
/** One number per source and sentence, after the sentence that cited it, as a paper does. */
export function anchors(spans: Span[], numbers: Map<string, number>): Anchor[] {
  if (!numbers.size) return [];
  const plain = plainOf(spans);
  const all: Anchor[] = [];
  const cite = (url: string, end: number) => {
    const number = numbers.get(keyOf(url));
    if (number === undefined) return;
    const rest = /[.!?](?=\s|$)|\n|$/.exec(plain.slice(end))!;
    const offset = end + rest.index + (/[.!?]/.test(rest[0]) ? 1 : 0);
    if (!all.some((a) => a.offset === offset && a.number === number)) all.push({ offset, number, url });
  };
  let at = 0;
  const walk = (spans: Span[]) => {
    for (const s of spans) {
      const end = at + plainOf([s]).length;
      if (s.t === 'link' && /^http/i.test(s.url)) cite(s.url, end);
      if (s.t !== 'link' && 'inside' in s) walk(s.inside);
      at = end;
    }
  };
  walk(spans);
  return all.sort((a, b) => a.offset - b.offset || a.number - b.number);
}
