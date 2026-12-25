import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { send } from '../bridge';
import { disarmHover } from '../hover';
import { IconView } from '../IconView';
import { KeyCaps } from '../KeyCaps';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { PaletteView, Row, Section } from '../types';
import { cardHeight, LeadCard } from './LeadCard';

type Line = { top: number; height: number } & ({ header: Section; first: boolean } | { row: Row; index: number });

const OVERSCAN = 240;

/** Every line has a stated height, so a list of thousands draws only what is on screen. */
function layout(sections: Section[], scale: number): { lines: Line[]; height: number; rowLine: number[] } {
  const px = (n: number) => Math.round(n * scale);
  const lines: Line[] = [];
  const rowLine: number[] = [];
  let top = 0;
  for (const section of sections) {
    if (section.title) {
      const height = px(lines.length ? 12 : 4) + px(14) + px(4);
      lines.push({ top, height, header: section, first: !lines.length });
      top += height;
    }
    for (const row of section.rows) {
      const height = row.card ? cardHeight(row.card, px) : px(38);
      rowLine.push(lines.length);
      lines.push({ top, height, row, index: rowLine.length - 1 });
      top += height;
    }
  }
  return { lines, height: top, rowLine };
}

export function Results({ view, sections, empty, scale }: { view: PaletteView; sections: Section[]; empty: string; scale: number }) {
  const scroller = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState({ from: 0, to: 800 });
  const { lines, height, rowLine } = useMemo(() => layout(sections, scale), [sections, scale]);
  const px = (n: number) => Math.round(n * scale);
  const insets = { top: px(46) + px(4), bottom: px(52) + px(8) };

  const track = () => {
    const el = scroller.current;
    if (!el) return;
    const from = el.scrollTop - insets.top;
    const next = { from: Math.floor(from / OVERSCAN) * OVERSCAN - OVERSCAN, to: Math.ceil((from + el.clientHeight) / OVERSCAN) * OVERSCAN + OVERSCAN };
    setRange((r) => (r.from === next.from && r.to === next.to ? r : next));
  };
  useEffect(() => {
    const el = scroller.current;
    el?.addEventListener('scroll', track, { passive: true });
    return () => el?.removeEventListener('scroll', track);
  }, []);

  // The core says when to follow: a pointer's own selection never moves the list.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    disarmHover();
    const line = lines[rowLine[view.selection] ?? -1];
    if (!line || view.selection === 0) {
      el.scrollTop = 0;
    } else {
      const above = line.top;
      const below = line.top + line.height + insets.top + insets.bottom - el.clientHeight;
      if (el.scrollTop > above) el.scrollTop = above;
      else if (el.scrollTop < below) el.scrollTop = below;
    }
    track();
  }, [view.tokens.follow, view.tokens.reset, lines]);

  if (!lines.length) {
    return (
      <div className="empty-results">
        <Symbol name="magnifyingglass" size="calc(26px * var(--scale))" />
        <span>{empty}</span>
      </div>
    );
  }
  return (
    <ScrollArea scroller={scroller} dissolve={{ top: px(78), bottom: px(80) }}>
      <div className="results" role="listbox" id="results" style={{ height: height + insets.top + insets.bottom }}>
        {lines
          .filter((l) => l.top + l.height >= range.from && l.top <= range.to)
          .map((l) =>
            'row' in l ? (
              <ResultRow key={`${l.index}-${l.row.id}`} row={l.row} index={l.index} top={l.top + insets.top} selected={l.index === view.selection} />
            ) : (
              <SectionHeader key={`h-${l.top}`} section={l.header} first={l.first} top={l.top + insets.top} />
            ),
          )}
      </div>
    </ScrollArea>
  );
}

/** A press that moves becomes a drag into another app, which Windows then follows by itself. */
function dragOut(down: React.PointerEvent, i: number) {
  if (down.button !== 0) return;
  const watch = new AbortController();
  const move = (e: PointerEvent) => {
    if (Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < 4) return;
    watch.abort();
    if (e.buttons & 1) void send('palette.drag', { i });
  };
  addEventListener('pointermove', move, { signal: watch.signal });
  addEventListener('pointerup', () => watch.abort(), { signal: watch.signal });
}

function SectionHeader({ section, first, top }: { section: Section; first: boolean; top: number }) {
  return (
    <div className="section-header" data-first={first || undefined} style={{ transform: `translateY(${top}px)` }}>
      <span>{section.title}</span>
      {section.subtitle && <span className="section-subtitle">{section.subtitle}</span>}
      {section.configure && (
        <button title={section.configure} aria-label={section.configure} onClick={() => send('palette.configure')}>
          <Symbol name="gearshape" />
        </button>
      )}
    </div>
  );
}

const ResultRow = memo(
  function ResultRow({ row, index, top, selected }: { row: Row; index: number; top: number; selected: boolean }) {
    if (row.card) {
      return <LeadCard card={row.card} index={index} top={top} selected={selected} />;
    }
    return (
      <div
        className="row"
        data-style={row.style}
        role="option"
        id={`row-${index}`}
        aria-selected={selected}
        style={{ transform: `translateY(${top}px)` }}
        onPointerDown={row.style === 'clip' ? (e) => dragOut(e, index) : undefined}
        onClick={(e) => send('palette.activate', { i: index, twice: e.detail > 1 })}
        onContextMenu={(e) => {
          e.preventDefault();
          send('palette.actionsAt', { i: index });
        }}
      >
        <span className="row-icon">
          {row.icon && <IconView icon={row.icon} />}
          {row.running && <i className="running-dot" />}
        </span>
        <span className="row-title">{row.title}</span>
        {row.subtitle && <span className="row-subtitle">{row.subtitle}</span>}
        {row.alias && <span className="alias">{row.alias}</span>}
        <span className="spacer" />
        {row.caps && <KeyCaps caps={row.caps} />}
        <span className="row-trailing" data-slot={row.slot !== undefined || undefined}>
          {row.trailing && <span className="row-kind">{row.trailing}</span>}
          {row.slot && (
            <span className="row-slot">
              <KeyCaps caps={['Ctrl', row.slot]} />
            </span>
          )}
        </span>
      </div>
    );
  },
  (a, b) => a.index === b.index && a.top === b.top && a.selected === b.selected && (a.row === b.row || JSON.stringify(a.row) === JSON.stringify(b.row)),
);
