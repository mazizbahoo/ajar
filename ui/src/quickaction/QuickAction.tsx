import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { Reply } from '../chat/Reply';
import { byName } from '../languages';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import { t } from '../t';
import '../dialog/dialog.css';
import '../chat/transcript.css';
import './quickaction.css';

/** Mirrors `panel` in `crates/app/src/quick_actions.rs`. */
interface View {
  title: string;
  symbol: string;
  state: 'running' | 'finished' | 'failed';
  message: string | null;
  text: string;
  diff: { k: 'equal' | 'inserted' | 'deleted'; text: string }[] | null;
  markdown: boolean;
  language: string | null;
  languages: string[] | null;
}

/** What a Quick Action came to, beside the pointer, before it goes anywhere. */
export function QuickAction() {
  const [view, setView] = useState<View | null>(null);
  const [scrolls, setScrolls] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const words = useRef<HTMLDivElement>(null);
  useEffect(
    () =>
      bridge.listen((event, payload) => {
        if (event !== 'quickaction') return;
        setView(payload as View | null);
        if (!payload) bridge.overlay?.({ width: 0, height: 0 });
      }),
    [],
  );
  const isShown = view !== null;
  useEffect(() => {
    if (isShown) box.current?.focus({ preventScroll: true });
  }, [isShown]);
  useLayoutEffect(() => {
    const [el, inner] = [box.current, words.current];
    if (!view || !el || !inner) return;
    const measure = () => {
      const [header, footer] = [el.querySelector('header')!.offsetHeight, el.querySelector('footer')!.offsetHeight];
      const height = inner.offsetHeight;
      el.style.setProperty('--header', `${header}px`);
      el.style.setProperty('--footer', `${footer}px`);
      el.style.height = `calc(${header + footer}px + clamp(var(--least), ${height}px, var(--most)))`;
      setScrolls(header + height + footer > el.offsetHeight);
      bridge.overlay?.({
        width: el.offsetWidth,
        height: el.offsetHeight,
        radius: parseFloat(getComputedStyle(el).borderRadius),
      });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(inner);
    return () => observer.disconnect();
  }, [isShown, view?.state]);
  if (!view) return null;

  const isDone = view.state === 'finished';
  const keys = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing || e.target instanceof HTMLSelectElement) return;
    const isCopy = e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'c';
    if (e.key === 'Escape') void send('quickaction.close');
    else if (e.key === 'Enter' && !(e.target instanceof HTMLButtonElement)) isDone && !e.repeat && void send('quickaction.replace');
    // What is selected in it is copied as anywhere.
    else if (isCopy && !getSelection()?.toString()) isDone && void send('quickaction.copy');
    else return;
    e.preventDefault();
  };
  return (
    <div ref={box} className="quickaction" role="dialog" aria-label={view.title} tabIndex={-1} data-scrolls={scrolls || undefined} onKeyDown={keys}>
      <ScrollArea>
        <div ref={words} className="quickaction-words" role="status" aria-busy={view.state === 'running'}>
          <Words view={view} />
        </div>
      </ScrollArea>
      <header>
        <span
          className="quickaction-title"
          onMouseDown={(e) => {
            if (e.button !== 0) return;
            e.preventDefault();
            bridge.startDrag?.();
          }}
        >
          <Symbol name={view.symbol} />
          <b>{view.title}</b>
        </span>
        {view.languages && <Languages all={view.languages} now={view.language} />}
      </header>
      <footer>
        <button className="modal-button" data-role="cancel" onClick={() => send('quickaction.close')}>
          {t('Dismiss')}
        </button>
        <button className="modal-button" disabled={!isDone} onClick={() => send('quickaction.copy')}>
          {t('Copy')}
        </button>
        <button className="modal-button" data-role="primary" disabled={!isDone} onClick={() => send('quickaction.replace')}>
          {t('Replace')}
        </button>
      </footer>
    </div>
  );
}

function Words({ view }: { view: View }) {
  if (view.state === 'failed') {
    return (
      <p className="quickaction-says">
        <Symbol name="exclamationmark.triangle" />
        <span>{view.message}</span>
      </p>
    );
  }
  if (view.state === 'running' && !view.text.trim()) {
    return (
      <p className="quickaction-says">
        <Symbol name="progress.indicator" />
        <span>{t('Working…')}</span>
      </p>
    );
  }
  if (view.diff?.length) {
    return (
      <p>
        {view.diff.map(({ k, text }, i) => {
          if (k === 'equal') return text;
          const Tag = k === 'inserted' ? 'ins' : 'del';
          return <Tag key={i}>{text}</Tag>;
        })}
      </p>
    );
  }
  return view.markdown ? <Reply text={view.text} arriving={view.state === 'running'} failed={false} /> : <p>{view.text}</p>;
}

/** The system's own list: it reaches past the panel, which ends where its text does. */
function Languages({ all, now }: { all: string[]; now: string | null }) {
  const named = useMemo(() => byName(all), [all]);
  return (
    <span className="quickaction-language">
      <select value={now ?? ''} aria-label={t('Translate to')} onChange={(e) => send('quickaction.language', { value: e.target.value })}>
        {named.map(([tag, name]) => (
          <option key={tag} value={tag}>
            {name}
          </option>
        ))}
      </select>
      <Symbol name="chevron.up.chevron.down" />
    </span>
  );
}
