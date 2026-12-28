'use client';
import { useRouter } from 'next/navigation';
import { useEffect, useRef, useState } from 'react';

interface Entry {
  title: string;
  page: string;
  href: string;
  text: string;
}
const base = process.env.NEXT_PUBLIC_BASE ?? '';

function find(all: Entry[], query: string) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const score = (e: Entry) => {
    const [title, page, text] = [e.title.toLowerCase(), e.page.toLowerCase(), e.text.toLowerCase()];
    let sum = 0;
    for (const w of words) {
      const at = title.startsWith(w) ? 9 : title.includes(w) ? 6 : page.includes(w) ? 3 : text.includes(w) ? 1 : 0;
      if (!at) return 0;
      sum += at;
    }
    return sum;
  };
  return all
    .map((e) => ({ e, n: score(e) }))
    .filter((x) => x.n > 0)
    .sort((a, b) => b.n - a.n)
    .slice(0, 8)
    .map((x) => x.e);
}

export function Search() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [entries, setEntries] = useState<Entry[] | 'failed'>();
  const [query, setQuery] = useState('');
  const [at, setAt] = useState(0);
  const router = useRouter();
  const open = () => {
    dialog.current?.showModal();
    if (!Array.isArray(entries))
      fetch(`${base}/search.json`)
        .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
        .then(setEntries)
        .catch(() => setEntries('failed'));
  };
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() !== 'k' || !(e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      open();
    };
    window.addEventListener('keydown', keys);
    return () => window.removeEventListener('keydown', keys);
  });
  const found = Array.isArray(entries) ? find(entries, query) : [];
  const go = (e?: Entry) => {
    if (!e) return;
    dialog.current?.close();
    router.push(e.href);
  };
  return (
    <>
      <button type="button" className="search-button" onClick={open}>
        Search docs <kbd>Ctrl K</kbd>
      </button>
      <dialog ref={dialog} className="search" aria-label="Search the docs" onClose={() => setQuery('')} onClick={(e) => e.target === dialog.current && dialog.current?.close()}>
        <input
          type="search"
          role="combobox"
          aria-expanded={found.length > 0}
          aria-controls="found"
          aria-activedescendant={found.length ? `found-${at}` : undefined}
          autoFocus
          placeholder="Search the docs"
          aria-label="Search the docs"
          value={query}
          onChange={(e) => (setQuery(e.target.value), setAt(0))}
          onKeyDown={(e) => {
            const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
            if (step && found.length) setAt((at + step + found.length) % found.length);
            else if (e.key === 'Enter') go(found[at]);
            else return;
            e.preventDefault();
          }}
        />
        <ul id="found" role="listbox" aria-label="Results">
          {found.map((e, i) => (
            <li key={e.href} role="presentation">
              <a id={`found-${i}`} role="option" tabIndex={-1} href={`${base}${e.href}`} aria-selected={i === at} onMouseMove={() => setAt(i)} onClick={(c) => (c.preventDefault(), go(e))}>
                {e.title}
                {e.page !== e.title && <span>{e.page}</span>}
              </a>
            </li>
          ))}
        </ul>
        <div role="status">
          {entries === 'failed' ? <p>The search couldn’t be loaded. Check your connection and open it again.</p> : query && Array.isArray(entries) && !found.length ? <p>Nothing about “{query}”. Try another word.</p> : null}
        </div>
      </dialog>
    </>
  );
}
