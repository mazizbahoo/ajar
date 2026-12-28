import { docs } from '../../lib/docs';
import { slug } from '../../lib/markdown';
import { branded } from '../../lib/site';

export const dynamic = 'force-static';

const plain = (text: string) =>
  branded(text)
    .replace(/\[\[([^\]]+)\]\]/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/[|`*>#-]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();

/** One entry for each page and each section of it. */
export function GET() {
  const entries = docs.flatMap((d) => {
    const [first = '', ...sections] = d.body.replace(/```[\s\S]*?```/g, '').split(/^#{2,3} /m);
    return [
      { title: d.title, page: d.title, href: d.href, text: `${d.description} ${plain(first)}` },
      ...sections.map((s) => {
        const [title = '', ...rest] = s.split('\n');
        return { title: plain(title), page: d.title, href: `${d.href}#${slug(title.replace(/[`*]/g, ''))}`, text: plain(rest.join('\n')) };
      }),
    ];
  });
  return Response.json(entries);
}
