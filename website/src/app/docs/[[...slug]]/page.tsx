import type { Metadata } from 'next';
import Link from 'next/link';
import { docs, groups } from '../../../lib/docs';
import { render } from '../../../lib/markdown';
import { brand } from '../../../lib/site';

interface Props {
  params: Promise<{ slug?: string[] }>;
}
export const dynamicParams = false;
export const generateStaticParams = () => docs.map((d) => ({ slug: d.path ? d.path.split('/') : [] }));

async function current({ params }: Props) {
  const path = ((await params).slug ?? []).join('/');
  return docs.findIndex((d) => d.path === path);
}
export async function generateMetadata(props: Props): Promise<Metadata> {
  const doc = docs[await current(props)]!;
  return { title: doc.title, description: doc.description };
}

export default async function Page(props: Props) {
  const i = await current(props);
  const doc = docs[i]!;
  const { html, headings } = render(doc.body);
  const [before, after] = [docs[i - 1], docs[i + 1]];
  const list = (
    <nav aria-label="Docs">
      {groups.map((g) => (
        <section key={g.name}>
          <h2>{g.name}</h2>
          <ul>
            {g.pages.map((p) => (
              <li key={p.path}>
                <Link href={p.href} aria-current={p === doc ? 'page' : undefined}>
                  {p.title}
                </Link>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </nav>
  );
  return (
    <div className="docs">
      <aside className="docs-side">{list}</aside>
      <details className="docs-menu">
        <summary>{doc.group}: {doc.title}</summary>
        {list}
      </details>
      <main id="main" className="prose">
        <h1>{doc.title}</h1>
        <p className="lead">{doc.description}</p>
        <div dangerouslySetInnerHTML={{ __html: html }} />
        <nav className="next" aria-label="Pages">
          {before ? <Link href={before.href}><span>Previous</span>{before.title}</Link> : <span />}
          {after && <Link href={after.href}><span>Next</span>{after.title}</Link>}
        </nav>
        <p className="mend">
          Something wrong on this page? <a href={`${brand.repository}/issues`}>Tell us on GitHub</a>.
        </p>
      </main>
      <aside className="docs-toc">
        {headings.length > 1 && (
          <nav aria-label="On this page">
            <h2>On this page</h2>
            <ul>
              {headings.filter((h) => h.depth === 2).map((h) => (
                <li key={h.id}>
                  <a href={`#${h.id}`}>{h.text}</a>
                </li>
              ))}
            </ul>
          </nav>
        )}
      </aside>
    </div>
  );
}
