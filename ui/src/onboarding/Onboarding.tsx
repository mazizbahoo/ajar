import { Fragment, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import logo from '../../../brand/png/logo-512.png';
import { bridge, send } from '../bridge';
import { act, Secret } from '../settings/Controls';
import { useKeys } from '../settings/Recorder';
import { LineView } from '../settings/Settings';
import type { Line } from '../settings/types';
import { Symbol } from '../Symbol';
import { IconView } from '../IconView';
import { Middle } from '../Middle';
import type { Look } from '../types';
import './onboarding.css';

interface Notice {
  keys: string;
  title: string;
  detail: string;
  warns: boolean;
  use?: string;
}
interface Shortcut {
  caps: string[];
  prefix: string | null;
  pressed: boolean[];
  /** The last cap is a key, and a plus stands before it. */
  joins: boolean;
  space: string;
  bound: boolean;
  confirmed: boolean;
  ready: boolean;
  notice: Notice | null;
  title: string;
  text: string;
  keys: string;
  label: string;
}
interface Way {
  title: string;
  sends: string;
  off: boolean;
}
interface Import {
  title: string;
  text: string;
  file: { name: string; more: string; isExport: boolean } | null;
  choose: string;
  drop: string;
  over: boolean;
  hint: string;
  remove: string;
  form: Line[] | null;
  items: Line[] | null;
  report: Line[] | null;
  importing: boolean;
  itemsTitle: string;
  count: number;
  failure: string | null;
  later: string;
}
interface Page {
  step: 'welcome' | 'import' | 'ready';
  import: Import | null;
  skip: Way | null;
  primary: Way | null;
  busy: boolean;
  at: number;
  steps: number;
  back: boolean;
  shortcut: Shortcut | null;
  login: boolean;
  symbols: string[];
  words: Record<'title' | 'text' | 'back' | 'login', string>;
}

/** Alone, a key does what it always does: the shortcut is made of more. */
const isPlain = (e: KeyboardEvent) => !e.ctrlKey && !e.altKey && !e.metaKey && !/^(Control|Alt|Meta|Shift)/.test(e.key) && !/^F\d+$/.test(e.key);

/** The guide of the first run. */
export function Onboarding(_: { look: Look }) {
  const [page, setPage] = useState<Page | null>(null);
  const [forward, setForward] = useState(true);
  const last = useRef(0);
  useEffect(() => {
    const stop = bridge.listen((event, payload) => {
      if (event !== 'step') return;
      const next = payload as Page;
      if (next.at !== last.current) setForward(next.at > last.current);
      last.current = next.at;
      setPage(next);
    });
    void send('onboarding.ready');
    const focused = () => void send('onboarding.focused');
    const blurred = () => void send('onboarding.blurred');
    window.addEventListener('focus', focused);
    window.addEventListener('blur', blurred);
    return () => {
      stop();
      window.removeEventListener('focus', focused);
      window.removeEventListener('blur', blurred);
    };
  }, []);
  const isLast = page?.step === 'ready';
  const locked = !!page?.shortcut?.confirmed;
  useKeys(!!isLast && !locked, 'onboarding', isPlain);
  const onward = () => {
    const way = page?.primary ?? page?.skip;
    if (way && !way.off) void send(`onboarding.${way.sends}`);
  };
  useEffect(() => {
    // Return goes on wherever the focus is, but on another button.
    const go = (e: KeyboardEvent) => {
      if (e.key !== 'Enter' || !isPlain(e) || e.repeat || locked || (e.target as Element).closest('button')) return;
      e.preventDefault();
      onward();
    };
    window.addEventListener('keydown', go);
    return () => window.removeEventListener('keydown', go);
  });

  if (!page) return null;
  const { words } = page;
  return (
    <main className="onboarding" data-back={!forward || undefined}>
      <div className="onboarding-page" key={page.step}>
        {page.shortcut ? <Try shortcut={page.shortcut} login={page.login} words={words} /> : page.import ? <Bring view={page.import} /> : <Welcome page={page} />}
      </div>
      <footer inert={locked || page.busy}>
        <div>
          {page.back && (
            <button className="onboarding-go glass" onClick={() => send('onboarding.back')}>
              <Symbol name="chevron.left" size={12} />
              {words.back}
            </button>
          )}
        </div>
        <div className="onboarding-dots" aria-hidden>
          {Array.from({ length: page.steps }, (_, i) => (
            <i key={i} data-now={i === page.at || undefined} />
          ))}
        </div>
        <div>
          {page.skip && <Go way={page.skip} isDefault={!page.primary} />}
          {page.busy && <Symbol name="progress.indicator" size={16} />}
          {page.primary && <Go way={page.primary} isDefault />}
        </div>
      </footer>
    </main>
  );
}

const Go = ({ way, isDefault }: { way: Way; isDefault: boolean }) => (
  <button className={isDefault ? 'onboarding-go' : 'onboarding-go glass'} data-primary={isDefault || undefined} disabled={way.off} onClick={() => send(`onboarding.${way.sends}`)}>
    {way.title}
    {isDefault && <kbd aria-hidden>↵</kbd>}
  </button>
);

/** A Raycast export: the file, its passphrase, what to bring, and what came. */
function Bring({ view: v }: { view: Import }) {
  const [open, setOpen] = useState(false);
  const items = useRef<HTMLDivElement>(null);
  const name = v.file?.name;
  useEffect(() => setOpen(false), [name]);
  useLayoutEffect(() => {
    if (open) items.current?.scrollIntoView({ block: 'start', behavior: document.documentElement.hasAttribute('data-still') ? 'auto' : 'smooth' });
  }, [open]);
  const form = v.form?.[0];
  const secret = form?.controls.find((c) => c.k === 'secret');
  const grid = v.items?.[0]?.controls ?? [];
  const all = grid.find((c) => c.k === 'go');
  return (
    <>
      <hgroup>
        <h2>{v.title}</h2>
        <p>{v.text}</p>
      </hgroup>
      <div className="onboarding-import" data-wide={v.file?.isExport || undefined} inert={v.importing}>
        <div className="onboarding-file" data-over={v.over || undefined}>
          <div>
            <button title={v.hint} data-empty={!v.file || undefined} onClick={() => send('onboarding.choose')}>
              {v.file ? (
                <>
                  <Symbol name="doc.zipper" size={26} weight={1.5} />
                  <span>
                    <strong>
                      <Middle text={v.file.name} />
                    </strong>
                    <small data-wrong={!v.file.isExport || undefined}>{v.file.more}</small>
                  </span>
                </>
              ) : (
                <>
                  <i>
                    <Symbol name="tray.and.arrow.down" size={26} weight={1.8} />
                  </i>
                  <span>
                    <strong>{v.choose}</strong>
                    <small>{v.drop}</small>
                  </span>
                </>
              )}
            </button>
            {v.file && (
              <button className="onboarding-forget" aria-label={v.remove} title={v.remove} onClick={() => send('onboarding.forget')}>
                <Symbol name="xmark" size={16} />
              </button>
            )}
          </div>
          {form && secret && (
            <div className="onboarding-secret settings-scope">
              <span>
                <strong>{form.title}</strong>
                <small>{form.subtitle}</small>
              </span>
              <Secret key={name} control={{ ...secret, prompt: '' }} />
            </div>
          )}
        </div>
        {v.items && (
          <div className="onboarding-items" ref={items} data-open={open || undefined}>
            <button aria-expanded={open} onClick={() => setOpen(!open)}>
              <Symbol name="chevron.right" size={11} weight={2.6} />
              <strong>{v.itemsTitle}</strong>
              <span>{v.count}</span>
            </button>
            {open && (
              <div>
                {grid.map(
                  (c) =>
                    c.k === 'tick' && (
                      <button key={c.id} role="checkbox" aria-checked={c.on} onClick={() => act(c, !c.on)}>
                        <span className="settings-icon">
                          <IconView icon={c.icon} points={20} />
                        </span>
                        {c.title}
                      </button>
                    ),
                )}
                {all?.k === 'go' && (
                  <button className="onboarding-all" onClick={() => act(all)}>
                    {all.text}
                  </button>
                )}
              </div>
            )}
          </div>
        )}
      </div>
      {v.report && (
        <div className="onboarding-report settings-scope">
          {v.report.map((l) => (
            <LineView key={l.id} line={l} />
          ))}
        </div>
      )}
      {v.failure && (
        <p className="onboarding-failure" role="alert">
          <Symbol name="exclamationmark.triangle.fill" size={14} />
          {v.failure}
        </p>
      )}
      {!v.file && <p className="onboarding-later">{v.later}</p>}
    </>
  );
}

function Welcome({ page }: { page: Page }) {
  const mark = useRef<HTMLImageElement>(null);
  useLayoutEffect(() => {
    // Where it comes to rest. Its box on the screen is still beside that, for the page slides in.
    const image = mark.current!;
    let [x, y] = [image.offsetWidth / 2, image.offsetHeight / 2];
    for (let e: HTMLElement | null = image; e; e = e.offsetParent as HTMLElement | null) (x += e.offsetLeft), (y += e.offsetTop);
    void send('onboarding.drawn', { x, y });
  }, []);
  const middle = Math.floor(page.symbols.length / 2);
  return (
    <>
      <img ref={mark} className="onboarding-mark" src={logo} alt="" width={84} height={84} />
      <hgroup>
        <h1>{page.words.title}</h1>
        <p>{page.words.text}</p>
      </hgroup>
      <div className="onboarding-strips" aria-hidden>
        <Strip symbols={page.symbols.slice(0, middle)} speed={13} />
        <Strip symbols={page.symbols.slice(middle)} speed={13 * 0.85} reversed />
      </div>
    </>
  );
}
/** Twice what goes round and one more, so it starts over unseen. */
function Strip({ symbols, speed, reversed }: { symbols: string[]; speed: number; reversed?: boolean }) {
  const length = symbols.length * 45;
  const all = Array.from({ length: Math.max(symbols.length * 2, 26) + 1 }, (_, i) => symbols[i % symbols.length]!);
  return (
    <div className="onboarding-strip" data-reversed={reversed} style={{ '--length': `${length}px`, '--time': `${length / speed}s` } as CSSProperties}>
      {all.map((s, i) => (
        <span key={i}>
          <Symbol name={s} size={14} />
        </span>
      ))}
    </div>
  );
}

/** A sentence with the shortcut set apart in it. */
function WithKeys({ text, keys }: { text: string; keys: string }) {
  const [before, after] = text.split('\u0001');
  return after === undefined ? (
    <>{text}</>
  ) : (
    <>
      {before}
      <strong>{keys}</strong>
      {after}
    </>
  );
}

function Try({ shortcut: s, login, words }: { shortcut: Shortcut; login: boolean; words: Page['words'] }) {
  const n = s.notice;
  return (
    <>
      <hgroup>
        <h2>{s.title}</h2>
        <p>
          <WithKeys text={s.text} keys={s.keys} />
        </p>
      </hgroup>
      <Keys shortcut={s} />
      <div className="onboarding-notice">
        {n && (
          <div role="status" inert={s.confirmed}>
            <div>
              <strong>
                {n.warns && <Symbol name="exclamationmark.triangle.fill" size={13} />}
                <span>
                  <WithKeys text={n.title} keys={n.keys} />
                </span>
              </strong>
              <p>{n.detail}</p>
            </div>
            {n.use && (
              <button onClick={() => send('onboarding.use')}>
                <WithKeys text={n.use} keys={n.keys} />
              </button>
            )}
          </div>
        )}
      </div>
      <label className="onboarding-login" inert={s.confirmed}>
        {words.login}
        <button role="switch" aria-checked={login} aria-label={words.login} onClick={() => send('onboarding.login', { on: !login })}>
          <i />
        </button>
      </label>
    </>
  );
}

/** The shortcut as keys on a keyboard, smaller where they would not fit. */
function Keys({ shortcut: s }: { shortcut: Shortcut }) {
  const row = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = row.current!;
    for (const scale of [1, 0.72, 0.52]) {
      el.style.setProperty('--unit', `${92 * scale}px`);
      if (el.scrollWidth <= el.clientWidth) break;
    }
  }, [s.caps.join(), s.joins]);
  return (
    <div className="onboarding-keys" ref={row} role="img" aria-label={`${s.label}: ${s.caps.join(' ')}`} data-unbound={!s.bound || undefined}>
      {s.caps.map((cap, i) => (
        <Fragment key={i}>
          {s.joins && i > 0 && i === s.caps.length - 1 && <Symbol name="plus" />}
          <kbd
            data-down={s.pressed[i] || undefined}
            data-wide={cap === s.space ? 'space' : i < s.caps.length - (s.joins ? 1 : 0) || undefined}
            data-name={cap.length > 2 || undefined}
          >
            {s.prefix && <small>{s.prefix}</small>}
            {cap}
          </kbd>
        </Fragment>
      ))}
    </div>
  );
}
