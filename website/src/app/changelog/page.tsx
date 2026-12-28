import type { Metadata } from 'next';
import { render } from '../../lib/markdown';
import { brand, file, releases } from '../../lib/site';

export const metadata: Metadata = { title: 'Changelog', description: `What changed in each version of ${brand.name}.` };

export default function Changelog() {
  // The file's own title and introduction are for readers on GitHub.
  const versions = file('CHANGELOG.md').replace(/^[\s\S]*?(?=^## )/m, '');
  return (
    <main id="main" className="prose narrow">
      <h1>Changelog</h1>
      <p className="lead">
        Every version, newest first. Downloads are on the <a href={releases}>releases page</a>.
      </p>
      <div dangerouslySetInnerHTML={{ __html: render(versions).html }} />
    </main>
  );
}
