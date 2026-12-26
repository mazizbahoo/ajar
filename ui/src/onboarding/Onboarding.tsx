import { Fragment, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import logo from '../../../brand/png/logo-512.png';
import { bridge, send } from '../bridge';
import { useKeys } from '../settings/Recorder';
import { Symbol } from '../Symbol';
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
interface Page {
  step: 'welcome' | 'ready';
  at: number;
  steps: number;
  back: boolean;
  shortcut: Shortcut | null;
  login: boolean;
  symbols: string[];
  words: Record<'title' | 'text' | 'back' | 'next' | 'start' | 'login', string>;
}

/** Alone, a key does what it always does: the shortcut is made of more. */
const isPlain = (e: KeyboardEvent) => !e.ctrlKey && !e.altKey && !e.metaKey && !/^(Control|Alt|Meta|Shift)/.test(e.code) && !/^F\d+$/.test(e.key);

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
  const onward = () => void send(isLast ? 'onboarding.finish' : 'onboarding.next');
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
        {page.shortcut ? <Try shortcut={page.shortcut} login={page.login} words={words} /> : <Welcome page={page} />}
      </div>
      <footer inert={locked}>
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
          <button className="onboarding-go" data-primary onClick={onward}>
            {isLast ? words.start : words.next}
            <kbd aria-hidden>↵</kbd>
          </button>
        </div>
      </footer>
    </main>
  );
}

function Welcome({ page }: { page: Page }) {
  const middle = Math.floor(page.symbols.length / 2);
  return (
    <>
      <img className="onboarding-mark" src={logo} alt="" width={84} height={84} />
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
