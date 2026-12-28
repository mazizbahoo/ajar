import type { Token, Tokens } from 'marked';

/** A picture in a text, with the size and tint its address or its tag asks for. */
export interface MarkdownImage {
  source: string;
  alt: string;
  width?: number;
  height?: number;
  tint?: string;
}

/** What a small picture may measure to stay in its line. */
const INLINE = { width: 160, height: 32 };

function dimension(text: string | null | undefined): number | undefined {
  return text && /^\+?\d+$/.test(text) && +text > 0 ? Math.min(+text, 512) : undefined;
}
function decoded(text: string): string {
  try {
    return decodeURIComponent(text.replace(/\+/g, ' '));
  } catch {
    return text;
  }
}
export function imageOf(source: string, alt = ''): MarkdownImage {
  const image: MarkdownImage = { source, alt };
  if (/^data:/i.test(source)) return image;
  for (const pair of source.split('#')[0]!.split('?').slice(1).join('?').split('&')) {
    const [name, value = ''] = pair.split('=', 2);
    if (name === 'width' || name === 'raycast-width') image.width = dimension(value);
    if (name === 'height' || name === 'raycast-height') image.height = dimension(value);
    if (name === 'tint' || name === 'raycast-tint-color') image.tint = decoded(value);
  }
  return image;
}
/** Only an `<img>` whose every attribute is known; anything else in angle brackets is no picture. */
export function imageTag(tag: string): MarkdownImage | null {
  const body = /^<img(\s[\s\S]*?)\s*\/?>$/.exec(tag)?.[1];
  if (body === undefined) return null;
  const fields = new Map<string, string>();
  const attribute = /\s+(src|alt|width|height)\s*=\s*(?:"([^"]*)"|'([^']*)')/y;
  let at = 0;
  while (body.slice(at).trim()) {
    attribute.lastIndex = at;
    const m = attribute.exec(body);
    if (!m || fields.has(m[1]!)) return null;
    fields.set(m[1]!, m[2] ?? m[3]!);
    at = attribute.lastIndex;
  }
  const source = fields.get('src');
  if (!source) return null;
  const image = imageOf(source, fields.get('alt'));
  if (fields.has('width')) image.width = dimension(fields.get('width'));
  if (fields.has('height')) image.height = dimension(fields.get('height'));
  return image;
}
export function inlineSize({ width, height }: MarkdownImage): { width: number; height: number } | null {
  const side = height ?? width;
  if (!side || side > INLINE.height || (width ?? side) > INLINE.width) return null;
  return { width: width ?? side, height: side };
}

/** The words alone, without their marks. */
export const plain = (tokens: Token[]): string =>
  tokens.map((t) => ('tokens' in t && t.tokens ? plain(t.tokens) : 'text' in t ? t.text : t.raw)).join('');
export function imageOfToken(t: Tokens.Image): MarkdownImage {
  return imageOf(t.href, t.tokens ? plain(t.tokens) : t.text);
}

function imageIn(t: Token): MarkdownImage | null {
  if (t.type === 'image') return imageOfToken(t as Tokens.Image);
  return t.type === 'html' ? imageTag(t.raw.trim()) : null;
}
/** Splits a paragraph where a picture is too large for a line, or is all there is. */
export function rowsOf(tokens: Token[]): ({ line: Token[] } | { image: MarkdownImage })[] {
  const rows: ({ line: Token[] } | { image: MarkdownImage })[] = [];
  let line: Token[] = [];
  const end = () => {
    if (line.some((t) => t.type !== 'text' || t.raw.trim())) rows.push({ line });
    line = [];
  };
  for (const t of tokens) {
    const image = imageIn(t);
    if (image && (!inlineSize(image) || tokens.length === 1)) {
      end();
      rows.push({ image });
    } else {
      line.push(t);
    }
  }
  end();
  return rows;
}

export const safeLink = (url: string) => /^(https?:\/\/|mailto:)/i.test(url);

const ENTITIES: Record<string, string> = {
  amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0', copy: '©', reg: '®', trade: '™', hellip: '…', mdash: '—', ndash: '–', lsquo: '‘', rsquo: '’', ldquo: '“', rdquo: '”', laquo: '«', raquo: '»',
  bull: '•', middot: '·', deg: '°', plusmn: '±', times: '×', divide: '÷', larr: '←', uarr: '↑', rarr: '→', darr: '↓', euro: '€', pound: '£', yen: '¥', sect: '§', para: '¶', infin: '∞', ne: '≠', le: '≤', ge: '≥',
};
/** `&lt;` and its like as what they stand for; one that is unknown stays as written. */
export const unescaped = (text: string) =>
  text.replace(/&(?:#(\d{1,7})|#x([\da-f]{1,6})|(\w+));/gi, (whole, ten?: string, sixteen?: string, name?: string) => {
    if (name) return ENTITIES[name] ?? whole;
    const point = ten ? +ten : parseInt(sixteen!, 16);
    return point > 0 && point <= 0x10ffff ? String.fromCodePoint(point) : '\ufffd';
  });
