import temml from 'temml';

export type Piece =
  | { t: 'text'; text: string }
  | { t: 'math'; tex: string; display: boolean; source: string }
  /** An opener with no closer yet, as in a reply that stops in an equation. It is shown as written. */
  | { t: 'unclosed'; source: string };

/** A reply is untrusted text; past these, a formula shows as its source. */
const MAX_LENGTH = 4000;
const MAX_DEPTH = 40;

function isTooDeep(tex: string) {
  let depth = 0;
  for (const c of tex.replace(/\\[\s\S]/g, '')) {
    if (c === '{') depth += 1;
    if (c === '}') depth -= 1;
    if (depth > MAX_DEPTH) return true;
  }
  return false;
}
const known = new Map<string, string | null>();
/** The formula as it can be drawn, or null when it can't. */
export function typeset(tex: string): string | null {
  const found = known.get(tex);
  if (found !== undefined) return found;
  const isSound = (tex: string) => {
    try {
      temml.renderToString(tex, { throwOnError: true, trust: false });
      return true;
    } catch {
      return false;
    }
  };
  // Columns with nothing around them still line up.
  const all = tex.length > MAX_LENGTH || isTooDeep(tex) ? [] : [tex, `\\begin{aligned} ${tex} \\end{aligned}`];
  const drawn = all.find((t, i) => (i === 0 || /[^\\]&/.test(tex)) && isSound(t)) ?? null;
  if (known.size > 2000) known.clear();
  known.set(tex, drawn);
  return drawn;
}
/** Draws it as elements of the page, never as markup. */
export function draw(tex: string, display: boolean, into: HTMLElement) {
  temml.render(typeset(tex)!, into, { throwOnError: false, trust: false, displayMode: display });
}

/** Past a code span's closing run of equal length, or past the opening run if none closes it. */
function codeSpanEnd(text: string, start: number) {
  const runFrom = (at: number) => /^`*/.exec(text.slice(at))![0].length;
  const run = runFrom(start);
  for (let i = start + run; i < text.length; ) {
    const length = runFrom(i);
    if (length === run) return i + length;
    i += Math.max(length, 1);
  }
  return start + run;
}
/** The first unescaped closer, short of any code span: a lone `$` pairs with the very next one. */
function closerAt(text: string, closer: string, start: number) {
  for (let i = start; i + closer.length <= text.length && text[i] !== '`'; i += text[i] === '\\' ? 2 : 1) {
    if (text.startsWith(closer, i)) return i;
  }
  return -1;
}
/** Pandoc's rule, which keeps "$5 and $10" prose: `$x$` hugs its content, no digit after. */
const isInlineDollar = (tex: string, after: string) => tex !== '' && !/^\s|\s$/.test(tex) && !/^\p{N}/u.test(after);

const OPENERS: [string, string, boolean][] = [
  ['\\(', '\\)', false],
  ['\\[', '\\]', true],
  ['$$', '$$', true],
  ['$', '$', false],
];
/** `\(…\)` and `$…$` inline, `\[…\]` and `$$…$$` display; code spans and `\$` stay text. */
export function pieces(text: string): Piece[] {
  const all: Piece[] = [];
  let plain = '';
  const flush = () => {
    if (plain) all.push({ t: 'text', text: plain });
    plain = '';
  };
  let i = 0;
  const keep = (end: number) => {
    plain += text.slice(i, end);
    i = end;
  };
  while (i < text.length) {
    if (text[i] === '`') {
      keep(codeSpanEnd(text, i));
      continue;
    }
    const opener = OPENERS.find(([open]) => text.startsWith(open, i));
    if (!opener) {
      // An escape is text as a whole, so `\$` never opens and `\\(` is no `\(`.
      keep(Math.min(i + (text[i] === '\\' ? 2 : 1), text.length));
      continue;
    }
    const [open, closer, display] = opener;
    const close = closerAt(text, closer, i + open.length);
    if (close < 0 && closer !== '$') {
      flush();
      all.push({ t: 'unclosed', source: text.slice(i) });
      return all;
    }
    const tex = text.slice(i + open.length, close);
    const end = close + closer.length;
    if (close < 0 || (closer === '$' && !isInlineDollar(tex, text.slice(end, end + 2)))) {
      keep(i + 1);
    } else if (!tex.trim()) {
      keep(end);
    } else {
      flush();
      all.push({ t: 'math', tex, display, source: text.slice(i, end) });
      i = end;
    }
  }
  flush();
  return all;
}
/** Drops an equation still arriving at the text's end; a lone `$` may be a price, so it stays. */
export function holdingBackUnclosed(text: string): string {
  const last = pieces(text).at(-1);
  return last?.t === 'unclosed' ? text.slice(0, text.length - last.source.length) : text;
}
