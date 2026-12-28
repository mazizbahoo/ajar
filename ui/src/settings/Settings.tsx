import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import logo from '../../../brand/png/logo-512.png';
import { bridge, send } from '../bridge';
import { IconView } from '../IconView';
import { Middle } from '../Middle';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { Look } from '../types';
import { act, Controls, One, Words } from './Controls';
import { Editor, type Editing } from './Editor';
import { Recorder, useRecording } from './Recorder';
import type { Group, Line, Page, Recording, Tab, Way } from './types';
import { CityPicker, Gallery, Strip } from './Widgets';
import './settings.css';

export function Settings(_: { look: Look }) {
  const [page, setPage] = useState<Page | null>(null);
  const [way, setWay] = useState<Way | null>(null);
  const [recording, setRecording] = useState<Recording | null>(null);
  const [editing, setEditing] = useState<Editing | null>(null);
  useEffect(() => {
    const stop = bridge.listen((event, payload) => {
      if (event === 'page') setPage(payload as Page);
      else if (event === 'way') setWay(payload as Way);
      else if (event === 'recorder') setRecording(payload as Recording | null);
      else if (event === 'editor') setEditing(payload as Editing | null);
    });
    const focus = () => void send('settings.focused');
    const blur = () => void send('settings.blurred');
    window.addEventListener('focus', focus);
    window.addEventListener('blur', blur);
    // A display came or went, or changed its size.
    const display = window.screen as unknown as Partial<EventTarget>;
    display.addEventListener?.('change', focus);
    void send('settings.ready');
    return () => {
      stop();
      window.removeEventListener('focus', focus);
      window.removeEventListener('blur', blur);
      display.removeEventListener?.('change', focus);
    };
  }, []);
  useRecording(recording?.action ?? null);
  const title = way?.title;
  useEffect(() => {
    if (title) document.title = title;
  }, [title]);
  if (!page || !way) return null;
  return (
    <Words value={{ words: way.words, recording }}>
      <div className="settings">
        <div className="settings-behind" inert={editing !== null}>
          <Sidebar way={way} />
          <Detail key={page.tab} page={page} way={way} />
        </div>
        {editing && <Panel key={editing.id} editing={editing} />}
        {recording && <Recorder recording={recording} />}
      </div>
    </Words>
  );
}

function Panel({ editing: e }: { editing: Editing }) {
  if (e.kind !== 'panel') return <Editor editing={e} />;
  const at = (...places: Group['place'][]) => e.groups.filter((g) => places.includes(g.place)).map((g, i) => <Section key={`${g.name}/${i}`} group={g} />);
  if (!e.wide) return <Editor editing={e}>{at(undefined)}</Editor>;
  const aside = (
    <>
      <ScrollArea className="editor-routes">
        <div role="listbox" aria-label={e.title}>
          {at('list')}
        </div>
      </ScrollArea>
      {at('bar')}
    </>
  );
  return (
    <Editor editing={e} aside={aside} head={<div className="editor-head">{at('head', 'tabs')}</div>}>
      {at(undefined)}
    </Editor>
  );
}

function TabIcon({ tab }: { tab: Tab }) {
  return (
    <span className="settings-icon">
      <IconView icon={{ t: 'tile', symbol: tab.symbol, tint: tab.tint }} points={20} />
    </span>
  );
}

function Sidebar({ way }: { way: Way }) {
  const [query, setQuery] = useState(way.query);
  const [lit, setLit] = useState(-1);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const search = (text: string) => {
    setQuery(text);
    setLit(-1);
    void send('settings.search', { text });
  };
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        field.current?.focus();
        field.current?.select();
      }
    };
    window.addEventListener('keydown', keys);
    return () => window.removeEventListener('keydown', keys);
  }, []);
  const all = way.sections.flatMap((s) => s.tabs);
  const found = query.trim() !== '';
  // What the core found last belongs to an older query until it answers.
  const results = found ? way.results : [];
  const go = (i: number) => {
    setLit(i);
    void send('settings.result', { index: i });
  };
  const keys = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') return search('');
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!step) {
      if (e.key === 'Enter' && results.length && lit < 0) go(0);
      return;
    }
    e.preventDefault();
    const count = found ? results.length : all.length;
    const now = found ? lit : all.findIndex((t) => t.slug === way.tab);
    const next = Math.min(Math.max(now + step, 0), count - 1);
    if (!count || next === now) return;
    if (found) go(next);
    else void send('settings.select', { tab: all[next]!.slug });
  };
  useLayoutEffect(() => {
    list.current?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' });
  }, [way.tab, lit]);
  return (
    <nav className="settings-sidebar" onKeyDown={keys}>
      <label className="settings-search">
        <Symbol name="magnifyingglass" size={13} />
        <input ref={field} value={query} placeholder={way.words.search} aria-label={way.words.search} spellCheck={false} onChange={(e) => search(e.target.value)} />
        {query && (
          <button aria-label={way.words.clearSearch} onClick={() => search('')}>
            <Symbol name="xmark.circle.fill" size={13} />
          </button>
        )}
      </label>
      {found && !results.length && way.query === query ? (
        <div className="settings-none">
          <Symbol name="magnifyingglass" size={34} weight={1.6} />
          <strong>{way.words.none}</strong>
          <span>{way.words.hint}</span>
        </div>
      ) : (
        <ScrollArea className="settings-tabs">
          <div ref={list} role="listbox" tabIndex={0}>
            {found ? (
              <>
                <h2>{way.words.results}</h2>
                {results.map((r, i) => (
                  <div key={`${r.tab.slug}/${r.section}/${r.name}`} className="settings-tab" role="option" aria-selected={i === lit} onClick={() => go(i)}>
                    <TabIcon tab={r.tab} />
                    <span>
                      {r.title}
                      <small>
                        <Middle text={r.path} />
                      </small>
                    </span>
                  </div>
                ))}
              </>
            ) : (
              way.sections.map((s) => (
                <section key={s.title}>
                  <h2>{s.title}</h2>
                  {s.tabs.map((t) => (
                    <div key={t.slug} className="settings-tab" role="option" aria-selected={t.slug === way.tab} onClick={() => send('settings.select', { tab: t.slug })}>
                      <TabIcon tab={t} />
                      <span>{t.title}</span>
                    </div>
                  ))}
                </section>
              ))
            )}
          </div>
        </ScrollArea>
      )}
    </nav>
  );
}

function Detail({ page, way }: { page: Page; way: Way }) {
  const scroller = useRef<HTMLDivElement>(null);
  const reveal = way.tab === page.tab ? way.reveal : null;
  useLayoutEffect(() => {
    if (reveal && scroller.current) return light(scroller.current, reveal);
  }, [reveal?.id]);
  const keys = (e: React.MouseEvent) => {
    // The buttons on the side of a mouse.
    if (e.button === 3 || e.button === 4) void send(e.button === 3 ? 'settings.back' : 'settings.forward');
  };
  return (
    <main className="settings-detail" onMouseUp={keys}>
      <header>
        <span className="settings-way">
          <button disabled={!way.back} aria-label={way.words.back} title={way.words.back} onClick={() => send('settings.back')}>
            <Symbol name="chevron.backward" size={14} />
          </button>
          <button disabled={!way.forward} aria-label={way.words.forward} title={way.words.forward} onClick={() => send('settings.forward')}>
            <Symbol name="chevron.forward" size={14} />
          </button>
        </span>
        <h1>{way.title}</h1>
      </header>
      <ScrollArea scroller={scroller} className="settings-page">
        <div className="settings-form">
          {page.groups.map((g, i) => (
            <Section key={`${g.name}/${i}`} group={g} />
          ))}
        </div>
      </ScrollArea>
    </main>
  );
}

/** Brings what a result names to the middle and lights a pill behind its name, for as long as the original does. */
function light(view: HTMLElement, { section, row }: { section: string | null; row: string | null }) {
  const groups = [...view.querySelectorAll<HTMLElement>('.settings-group')].filter((g) => g.dataset.name === section);
  const rows = groups.flatMap((g) => [...g.querySelectorAll<HTMLElement>('[data-row]')]);
  const target = row ? rows.find((r) => r.dataset.row === row) : (groups.map((g) => g.querySelector<HTMLElement>('h2')).find((h) => h) ?? groups[0]);
  if (!target) return;
  const box = target.getBoundingClientRect();
  const from = view.scrollTop;
  const middle = from + box.top - view.getBoundingClientRect().top - (view.clientHeight - box.height) / 2;
  const to = Math.min(Math.max(middle, 0), view.scrollHeight - view.clientHeight);
  const still = document.documentElement.hasAttribute('data-still');
  const start = performance.now();
  let frame = 0;
  const glide = (now: number) => {
    const t = Math.min(1, Math.max(0, now - start) / 180);
    view.scrollTop = from + (to - from) * (1 - (1 - t) ** 3);
    if (t < 1) frame = requestAnimationFrame(glide);
  };
  if (still) view.scrollTop = to;
  else frame = requestAnimationFrame(glide);
  const name = target.querySelector<HTMLElement>('.settings-name') ?? target;
  name.dataset.lit = 'on';
  const fade = setTimeout(() => (name.dataset.lit = 'out'), 2000);
  const done = setTimeout(() => delete name.dataset.lit, 2600);
  return () => {
    cancelAnimationFrame(frame);
    clearTimeout(fade);
    clearTimeout(done);
    delete name.dataset.lit;
  };
}

function Section({ group }: { group: Group }) {
  return (
    <section className="settings-group" data-name={group.name} data-off={group.off} inert={group.off} data-long={group.lines.length > 60 || undefined}>
      {group.title && (
        <h2>
          <span className="settings-name">{group.title}</span>
          {group.beside && <small>{group.beside}</small>}
        </h2>
      )}
      <div className="settings-card">
        {group.lines.map((l) => (
          <LineView key={l.id} line={l} />
        ))}
      </div>
      {group.footer && <p>{group.footer}</p>}
    </section>
  );
}

export function LineView({ line: l }: { line: Line }) {
  if (l.kind === 'filter') return <Filter line={l} />;
  if (l.kind === 'strip') return <Strip line={l} />;
  if (l.kind === 'gallery') return <Gallery line={l} />;
  if (l.kind === 'city') return <CityPicker line={l} />;
  if (l.kind === 'note') {
    return (
      <div className="settings-line" data-kind="note" data-middle={l.middle}>
        {l.title}
      </div>
    );
  }
  if (l.hero) {
    return (
      <div className="settings-hero">
        <img src={logo} alt="" width={88} height={88} />
        <strong>{l.hero.name}</strong>
        <span>{l.hero.version}</span>
        <p>{l.hero.text}</p>
      </div>
    );
  }
  const choice = l.controls[0];
  if (choice?.k === 'choose') {
    return (
      <button className="settings-route" role="option" aria-selected={choice.on} onClick={() => act(choice)}>
        <span className="settings-icon">{l.icon && <IconView icon={l.icon} points={20} />}</span>
        <span className="settings-words">
          <span className="settings-title">{l.title}</span>
          <small>{l.subtitle}</small>
        </span>
      </button>
    );
  }
  const only = l.controls.length === 1 ? l.controls[0] : undefined;
  // One that stands before the words, or in their place.
  const first = l.leads || l.controls[0]?.k === 'name' ? l.controls[0] : undefined;
  // A press on the words of a switch turns it, as a press on the switch does.
  const flip = only?.k === 'toggle' && !only.off && !l.off ? () => act(only, !only.on) : only?.k === 'link' ? () => act(only) : undefined;
  return (
    <div
      className="settings-line"
      data-kind={l.kind}
      data-row={l.name}
      data-lead={l.lead}
      data-leads={l.leads}
      data-off={l.off}
      data-faint={l.faint}
      data-top={l.top}
      data-stacked={l.stacked}
      data-tone={l.tone}
      data-strong={l.strong}
      data-says={l.says}
      inert={l.off}
    >
      {first && l.leads && <One control={first} line={l} />}
      {l.icon && (
        <span className="settings-icon">
          <IconView icon={l.icon} points={l.lead ? 30 : 20} />
        </span>
      )}
      {first?.k === 'name' && (
        <span className="settings-words">
          <One control={first} line={l} />
          <small>{l.subtitle}</small>
        </span>
      )}
      {l.title && l.kind !== 'bar' && (
        <span className="settings-words" onClick={flip}>
          <span className="settings-title">
            <span className="settings-name">{l.path ? <Middle text={l.title} /> : l.title}</span>
            {l.beside && <small>{l.beside}</small>}
          </span>
          {l.subtitle && (
            <small title={l.wrap ? undefined : l.subtitle} data-wrap={l.wrap || Boolean(l.name) || undefined}>
              {l.subtitle}
            </small>
          )}
          {l.redacted && <Redacted {...l.redacted} />}
        </span>
      )}
      {l.progress && (
        <span className="settings-progress">
          <progress aria-label={l.progress.label} value={l.progress.fraction} max={1} />
          {l.progress.text && (
            <small>
              <span>{l.progress.text}</span>
              <span>{l.progress.share}</span>
            </small>
          )}
        </span>
      )}
      {l.meter && (
        <span className="settings-meter">
          <i>
            <i style={{ width: `${l.meter.fraction * 100}%` }} />
          </i>
          {l.meter.text}
        </span>
      )}
      <Controls line={l} only={first ? l.controls.slice(1) : undefined} />
    </div>
  );
}

function Redacted({ text, show, hide }: { text: string; show: string; hide: string }) {
  const [shown, setShown] = useState(false);
  const word = shown ? hide : show;
  return (
    <button className="settings-redacted" title={word} aria-label={shown ? `${text}. ${hide}` : show} aria-pressed={shown} onClick={() => setShown(!shown)}>
      {text}
    </button>
  );
}

function Filter({ line }: { line: Line }) {
  const [text, setText] = useState(line.value ?? '');
  const field = useRef<HTMLInputElement>(null);
  const set = (text: string) => {
    setText(text);
    void send('settings.filter', { text });
  };
  return (
    <div className="settings-line" data-kind="filter" onClick={() => field.current?.focus()}>
      <Symbol name="magnifyingglass" size={13} />
      <input ref={field} value={text} placeholder={line.prompt} aria-label={line.prompt} spellCheck={false} onChange={(e) => set(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && set('')} />
      {text && (
        <button className="settings-clear" onClick={() => set('')}>
          <Symbol name="xmark.circle.fill" size={14} />
        </button>
      )}
    </div>
  );
}
