import { Marked, type Tokens } from 'marked';
import { base, branded } from './site';

const escape = (text: string) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
export const slug = (text: string) =>
  text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s-]/gu, '')
    .trim()
    .replace(/\s+/g, '-');

/** `[[Ctrl Shift F]]` is a chord, one cap for each key. */
const keys = {
  name: 'keys',
  level: 'inline' as const,
  start: (src: string) => src.indexOf('[['),
  tokenizer(src: string) {
    const m = /^\[\[([^\]]+)\]\]/.exec(src);
    return m ? { type: 'keys', raw: m[0], text: m[1]! } : undefined;
  },
  renderer: (token: Tokens.Generic) => `<span class="keys">${escape(token.text).replace('Caps Lock', 'Caps\u00a0Lock').split(' ').map((k) => `<kbd>${k}</kbd>`).join('')}</span>`,
};

export interface Heading {
  id: string;
  text: string;
  depth: number;
}

export function render(source: string): { html: string; headings: Heading[] } {
  const headings: Heading[] = [];
  const marked = new Marked({
    extensions: [keys],
    renderer: {
      heading({ tokens, depth, text }) {
        const plain = text.replace(/[`*]/g, '');
        const id = slug(plain);
        headings.push({ id, text: plain, depth });
        return `<h${depth} id="${id}"><a href="#${id}">${this.parser.parseInline(tokens)}</a></h${depth}>`;
      },
      link({ href, tokens }) {
        const inner = this.parser.parseInline(tokens);
        const [path = '', hash] = href.split('#');
        if (path.startsWith('/')) return `<a href="${base}${path}/${hash ? `#${hash}` : ''}">${inner}</a>`;
        return `<a href="${escape(href)}">${inner}</a>`;
      },
      image({ href, text }) {
        return `<img src="${base}${escape(href)}" alt="${escape(text)}" loading="lazy">`;
      },
      table(token) {
        const cells = (row: Tokens.TableCell[], tag: string) => `<tr>${row.map((c) => `<${tag}>${this.parser.parseInline(c.tokens)}</${tag}>`).join('')}</tr>`;
        return `<div class="table" tabindex="0"><table><thead>${cells(token.header, 'th')}</thead><tbody>${token.rows.map((r) => cells(r, 'td')).join('')}</tbody></table></div>`;
      },
    },
  });
  return { html: marked.parse(branded(source), { async: false }), headings };
}
