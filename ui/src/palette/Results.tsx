import { memo, useMemo } from 'react';
import { send } from '../bridge';
import { IconView } from '../IconView';
import { KeyCaps } from '../KeyCaps';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { Empty, Meeting, PaletteView, Row, Section } from '../types';
import { Middle } from '../Middle';
import { WidgetRow } from '../widgets/WidgetRow';
import { timeOf } from '../chat/model';
import { cardHeight, LeadCard } from './LeadCard';
import { useWindowed } from './useWindowed';

type Line = { top: number; height: number } & ({ header: Section; first: boolean } | { row: Row; index: number });

/** Rows titled by a window, whose end says as much as its start. */
const OF_WINDOWS = ['pick', 'window', 'minimized'];
function layout(sections: Section[], scale: number): { lines: Line[]; height: number; rowLine: number[] } {
  const px = (n: number) => Math.round(n * scale);
  const lines: Line[] = [];
  const rowLine: number[] = [];
  let top = 0;
  for (const section of sections) {
    if (section.title) {
      // The row of widgets above it leaves the first one first.
      const first = !lines.some((l) => 'header' in l || l.row.card?.kind !== 'widgets');
      const height = px(first ? 4 : 12) + px(14) + px(4);
      lines.push({ top, height, header: section, first });
      top += height;
    }
    for (const row of section.rows) {
      const height = row.card?.kind === 'widgets' ? px(64) + px(4) : row.card ? cardHeight(row.card, px) : px(row.style === 'quicklink' || row.style === 'room' || row.style === 'chat' ? 46 : 38);
      rowLine.push(lines.length);
      lines.push({ top, height, row, index: rowLine.length - 1 });
      top += height;
    }
  }
  return { lines, height: top, rowLine };
}

export function Results({ view, sections, empty, scale }: { view: PaletteView; sections: Section[]; empty: Empty; scale: number }) {
  const { lines, height, rowLine } = useMemo(() => layout(sections, scale), [sections, scale]);
  const px = (n: number) => Math.round(n * scale);
  const insets = { top: px(46) + px(4), bottom: px(52) + px(8) };
  const { scroller, shown } = useWindowed(view, lines, lines[rowLine[view.selection] ?? -1], view.selection === 0, insets);

  if (!lines.length) return <EmptyResults text={empty} />;
  return (
    <ScrollArea scroller={scroller} dissolve={{ top: px(78), bottom: px(80) }}>
      <div className="results" role="listbox" id="results" style={{ height: height + insets.top + insets.bottom }}>
        {shown.map((l) =>
          'row' in l && l.row.card?.kind === 'widgets' ? (
            <WidgetRow key="widgets" top={l.top + insets.top} selected={view.widget ?? undefined} />
          ) : 'row' in l ? (
            <ResultRow key={`${l.index}-${l.row.id}`} row={l.row} index={l.index} top={l.top + insets.top} selected={l.index === view.selection} />
          ) : (
            <SectionHeader key={`h-${l.top}`} section={l.header} first={l.first} top={l.top + insets.top} />
          ),
        )}
      </div>
    </ScrollArea>
  );
}

export function EmptyResults({ text: empty }: { text: Empty }) {
  if (!empty) return null;
  const { text, detail, symbol } = typeof empty === 'string' ? { text: empty, detail: '', symbol: 'magnifyingglass' } : empty;
  return (
    <div className="empty-results">
      <Symbol name={symbol} size="calc(26px * var(--scale))" />
      <span>{text}</span>
      {detail && <small>{detail}</small>}
    </div>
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

/** Only the box itself ticks; the rest of the row selects. */
function Box({ check, index }: { check: NonNullable<Row['check']>; index: number }) {
  const click = (e: React.MouseEvent) => {
    e.stopPropagation();
    void send('palette.check', { i: index });
  };
  return (
    <span className="row-check" role="checkbox" aria-checked={check.on} aria-disabled={!!check.locked} title={check.locked} onClick={click}>
      <Symbol name={check.locked ? 'lock.fill' : check.on ? 'checkmark.square.fill' : 'square'} />
    </span>
  );
}

/** The time, then a pill in a slot of one width, so that pills stand in one straight column. */
function Timing({ of: m }: { of: Meeting }) {
  return (
    <span className="row-kind meeting-timing" data-live={m.is_live || undefined}>
      <span>{m.range}</span>
      <span className="meeting-pill" data-on={m.pill !== null || undefined} data-imminent={m.is_imminent || undefined}>
        {m.room.map((text) => (
          <span key={text} aria-hidden data-room>
            {text}
          </span>
        ))}
        <span>{m.pill}</span>
      </span>
    </span>
  );
}

const ResultRow = memo(
  function ResultRow({ row, index, top, selected }: { row: Row; index: number; top: number; selected: boolean }) {
    if (row.card && row.card.kind !== 'widgets') {
      return <LeadCard card={row.card} index={index} top={top} selected={selected} />;
    }
    return (
      <div
        className="row"
        data-style={row.style}
        data-live={row.meeting?.is_live || undefined}
        role="option"
        id={`row-${index}`}
        aria-selected={selected}
        style={{ transform: `translateY(${top}px)` }}
        onPointerDown={row.drags ? (e) => dragOut(e, index) : undefined}
        onClick={(e) => send('palette.activate', { i: index, twice: e.detail > 1 })}
        onContextMenu={(e) => {
          e.preventDefault();
          send('palette.actionsAt', { i: index });
        }}
      >
        {row.place !== undefined && (
          <span className="row-place" data-picked={row.place > 0 || undefined}>
            {row.place || ''}
          </span>
        )}
        {row.check ? (
          <Box check={row.check} index={index} />
        ) : (
          <span className="row-icon">
            {row.icon && <IconView icon={row.icon} />}
            {row.running && <i className="running-dot" />}
          </span>
        )}
        {row.meeting && <i className="calendar-bar" style={{ background: row.meeting.color ?? undefined }} />}
        <span className="row-title">
          {row.prefix && <span className="row-prefix">{row.prefix}</span>}
          {row.style && OF_WINDOWS.includes(row.style) ? <Middle text={row.title} keep={14} /> : row.title}
        </span>
        {row.subtitle && <span className="row-subtitle">{['quicklink', 'menu', 'file-check'].includes(row.style ?? '') ? <Middle text={row.subtitle} keep={14} /> : row.subtitle}</span>}
        {row.note && <span className="row-note">{row.note}</span>}
        {row.alias && <span className="alias">{row.alias}</span>}
        <span className="spacer" />
        {row.badge && (
          <span className="row-badge">
            <Symbol name={row.badge} />
          </span>
        )}
        {row.caps && <KeyCaps caps={row.caps} />}
        {row.at !== undefined && <time className="row-time">{timeOf(row.at)}</time>}
        <span className="row-trailing" data-slot={row.slot !== undefined || undefined}>
          {row.trailing && <span className="row-kind">{row.trailing}</span>}
          {row.meeting && <Timing of={row.meeting} />}
          {row.slot && (
            <span className="row-slot">
              <KeyCaps caps={['Ctrl', row.slot]} />
            </span>
          )}
        </span>
        {row.check && row.icon && (
          <span className="row-icon">
            <IconView icon={row.icon} />
          </span>
        )}
      </div>
    );
  },
  (a, b) => a.index === b.index && a.top === b.top && a.selected === b.selected && (a.row === b.row || JSON.stringify(a.row) === JSON.stringify(b.row)),
);
