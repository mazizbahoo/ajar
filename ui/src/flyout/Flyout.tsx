import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { IconView } from '../IconView';
import { Symbol } from '../Symbol';
import type { Icon } from '../types';
import './flyout.css';

interface Limit {
  title: string;
  reset: string | null;
  used: string;
  fraction: number;
  /** How far its time has gone. */
  pace: number | null;
  level: 'normal' | 'high' | 'critical';
  warning: string | null;
}
interface Card {
  icon: Icon;
  title: string;
  plan: string | null;
  note: string | null;
  says: string | null;
  windows: Limit[];
}
interface Item {
  k: 'item';
  id: string;
  title: string;
  sub: string | null;
  on: boolean;
  enabled: boolean;
  items: Row[];
  symbol: string | null;
  /** Paints the symbol; empty is a calendar without a colour. */
  color: string | null;
  /** The key that chooses it. */
  key: string | null;
}
/** Mirrors `crates/app/src/flyout.rs`. */
type Row = { k: 'card'; card: Card } | { k: 'heading'; title: string } | { k: 'line' } | Item;

const isItem = (row: Row): row is Item => row.k === 'item' && row.enabled;

/** What an icon in the notification area opens. */
export function Flyout() {
  const [rows, setRows] = useState<Row[] | null>(null);
  /** The item whose own list is shown in its place. */
  const [inside, setInside] = useState<string | null>(null);
  const [lit, setLit] = useState<string | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(
    () =>
      bridge.listen((event, payload) => {
        if (event !== 'flyout') return;
        const next = payload as { rows: Row[] } | null;
        setRows(next?.rows ?? null);
        if (next) return;
        setInside(null);
        setLit(null);
        bridge.overlay?.({ width: 0, height: 0 });
      }),
    [],
  );
  const page = rows?.find((r): r is Item => r.k === 'item' && r.id === inside);
  const shown = page?.items.length ? page.items : rows;
  useLayoutEffect(() => {
    const el = box.current;
    if (!shown || !el) return;
    el.focus({ preventScroll: true });
    bridge.overlay?.({
      width: el.offsetWidth,
      height: el.offsetHeight,
      radius: parseFloat(getComputedStyle(el).borderRadius),
    });
  }, [shown]);
  if (!shown) return null;

  const enter = (id: string | null) => {
    setInside(id);
    setLit(null);
  };
  const press = (item: Item) => (item.items.length ? enter(item.id) : void send('flyout.choose', { id: item.id }));
  const byKey = (key: string) => shown.filter(isItem).find((r) => r.key?.toLowerCase() === key.toLowerCase());
  const onKeyDown = (e: React.KeyboardEvent) => {
    const all = shown.filter(isItem);
    const at = all.findIndex((i) => i.id === lit);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const next = e.key === 'ArrowDown' ? at + 1 : at < 0 ? all.length - 1 : at - 1;
      setLit(all[(next + all.length) % all.length]?.id ?? null);
    } else if (e.key === 'Enter' || e.key === ' ') {
      if (all[at]) press(all[at]);
    } else if (e.key === 'ArrowRight') {
      if (all[at]?.items.length) enter(all[at].id);
    } else if (e.key === 'ArrowLeft' && page) enter(null);
    else if (e.key === 'Escape') {
      if (page) enter(null);
      else void send('flyout.close');
    } else if (!e.ctrlKey && !e.altKey && !e.metaKey && byKey(e.key)) press(byKey(e.key)!);
    else return;
    e.preventDefault();
  };
  return (
    <div ref={box} className="flyout" role="menu" tabIndex={-1} onKeyDown={onKeyDown} onPointerLeave={() => setLit(null)}>
      {page && (
        <button className="flyout-back" tabIndex={-1} onClick={() => enter(null)}>
          <Symbol name="chevron.left" weight={2.4} />
          {page.title}
        </button>
      )}
      {shown.map((row, i) => {
        if (row.k === 'line') return <hr key={i} />;
        if (row.k === 'heading') return <h2 key={i}>{row.title}</h2>;
        if (row.k === 'card') return <Section key={i} card={row.card} />;
        return (
          <button
            key={i}
            role={page ? 'menuitemradio' : 'menuitem'}
            aria-checked={page ? row.on : undefined}
            aria-haspopup={row.items.length > 0 || undefined}
            className="flyout-item"
            disabled={!row.enabled}
            data-lit={row.id === lit || undefined}
            tabIndex={-1}
            onPointerMove={() => setLit(row.enabled ? row.id : null)}
            onClick={() => press(row)}
          >
            {row.symbol && (
              <span className="flyout-icon" data-tint={!!row.color || undefined} style={{ color: row.color || undefined }}>
                <Symbol name={row.symbol} />
              </span>
            )}
            {page && <span className="flyout-check">{row.on && <Symbol name="checkmark" weight={2.4} />}</span>}
            <span>
              <span>{row.title}</span>
              {row.sub && <small>{row.sub}</small>}
            </span>
            {row.key && <kbd>{row.key}</kbd>}
            {row.items.length > 0 && <Symbol name="chevron.right" />}
          </button>
        );
      })}
    </div>
  );
}

function Section({ card }: { card: Card }) {
  return (
    <section className="usage-section" aria-label={card.title}>
      <header>
        <IconView icon={card.icon} />
        <b>{card.title}</b>
        {card.plan && <small>{card.plan}</small>}
        <span className="spacer" />
        {card.note && <small>{card.note}</small>}
      </header>
      {card.says && <p>{card.says}</p>}
      {card.windows.map((w, i) => (
        <div key={i} className="usage-window">
          <div>
            <span>{w.title}</span>
            {w.reset && <small>{w.reset}</small>}
            <span className="spacer" />
            <strong>{w.used}</strong>
          </div>
          <span className="usage-meter" data-level={w.level} aria-hidden>
            <i style={{ width: `${w.fraction * 100}%` }} />
            {w.pace !== null && <b style={{ left: `${w.pace * 100}%` }} />}
          </span>
          {w.warning && <small className="usage-warning">{w.warning}</small>}
        </div>
      ))}
    </section>
  );
}
