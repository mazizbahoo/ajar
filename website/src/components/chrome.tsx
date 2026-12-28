import Link from 'next/link';
import { docs } from '../lib/docs';
import { base, brand, notice, version } from '../lib/site';
import { Search } from './search';

export function Header() {
  return (
    <header className="top">
      <Link href="/" className="wordmark">
        <img src={`${base}/brand/favicon.svg`} alt="" width={28} height={28} />
        {brand.name}
      </Link>
      <nav aria-label="Main">
        <Link href="/docs/">Docs</Link>
        <Link href="/changelog/">Changelog</Link>
        <Link href="/roadmap/">Roadmap</Link>
        <a href={brand.repository}>GitHub</a>
      </nav>
      <Search />
    </header>
  );
}

export function Footer() {
  return (
    <footer className="foot">
      <p>
        {brand.name} {version} is an <strong>unofficial port</strong> of <a href={notice}>Tinycast</a>, the open-source launcher for macOS. It is not made, reviewed or endorsed by the people behind Tinycast, Raycast, Apple or Microsoft.
      </p>
      <p>
        {brand.copyright}. Free software under the <a href={`${brand.repository}/blob/main/LICENSE`}>AGPL-3.0</a>. This site sets no cookies and counts no visitors.
      </p>
    </footer>
  );
}

/** Docs pages linked by their own titles, so a renamed page can't leave a stale name behind. */
export function DocLink({ path, children }: { path: string; children?: React.ReactNode }) {
  const doc = docs.find((d) => d.path === path);
  if (!doc) throw new Error(`No docs page ${path}`);
  return <Link href={doc.href}>{children ?? doc.title}</Link>;
}
