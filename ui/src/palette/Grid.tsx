import { memo, useMemo } from 'react';
import { send } from '../bridge';
import { ScrollArea } from '../ScrollArea';
import type { Body, PaletteView, Row, Section } from '../types';
import { EmptyResults } from './Results';
import { useWindowed } from './useWindowed';

type GridBody = Extract<Body, { kind: 'grid' }>;
type Line = { top: number; height: number } & ({ header: Section; first: boolean } | { start: number; cells: Row[] });

/** The panel has a fixed width, so square cells need no measuring. */
function layout(body: GridBody, scale: number) {
  const px = (n: number) => Math.round(n * scale);
  const inset = px(16);
  const gap = px(8);
  const size = (px(750) - inset * 2 - gap * (body.columns - 1)) / body.columns;
  const lines: Line[] = [];
  let top = 0;
  let start = 0;
  for (const header of body.sections) {
    const height = (lines.length ? px(14) : px(4)) + px(14) + gap;
    lines.push({ top, height, header, first: !lines.length });
    top += height;
    for (let i = 0; i < header.rows.length; i += body.columns) {
      lines.push({ top, height: size, start: start + i, cells: header.rows.slice(i, i + body.columns) });
      top += size + (i + body.columns < header.rows.length ? gap : 0);
    }
    start += header.rows.length;
  }
  return { lines, height: top, size, gap, inset };
}

export function Grid({ view, body, scale }: { view: PaletteView; body: GridBody; scale: number }) {
  const { lines, height, size, gap, inset } = useMemo(() => layout(body, scale), [body, scale]);
  const px = (n: number) => Math.round(n * scale);
  const insets = { top: px(46) + px(4), bottom: px(52) + px(8) };
  const holds = (l: Line) => 'cells' in l && view.selection >= l.start && view.selection < l.start + l.cells.length;
  const selected = lines.find(holds);
  // The first row brings its header along.
  const { scroller, shown } = useWindowed(view, lines, selected, selected === lines[1], insets);

  if (!lines.length) return <EmptyResults text={body.empty} />;
  const glyph = Math.min(Math.max(size * 0.48, 30), 52);
  return (
    <ScrollArea scroller={scroller} dissolve={{ top: px(78), bottom: px(80) }}>
      <div
        className="results emoji-grid"
        role="grid"
        id="results"
        style={{ height: height + insets.top + insets.bottom, '--cell': `${size}px`, '--gap': `${gap}px`, '--glyph': `${glyph}px`, '--blur': `${Math.max(16, size * 0.28)}px`, '--inset': `${inset}px` } as React.CSSProperties}
      >
        {shown.map((l) =>
          'cells' in l ? (
            <GridRow key={`r-${l.start}`} cells={l.cells} start={l.start} top={l.top + insets.top} selected={holds(l) ? view.selection - l.start : -1} />
          ) : (
            <div key={`h-${l.top}`} className="emoji-header" data-first={l.first || undefined} style={{ transform: `translateY(${l.top + insets.top}px)` }}>
              <span>{l.header.title}</span>
              <span className="emoji-count">{l.header.subtitle}</span>
            </div>
          ),
        )}
      </div>
    </ScrollArea>
  );
}

const GridRow = memo(
  function GridRow({ cells, start, top, selected }: { cells: Row[]; start: number; top: number; selected: number }) {
    return (
      <div className="emoji-row" role="row" style={{ transform: `translateY(${top}px)` }}>
        {cells.map((cell, i) => (
          <div
            key={i}
            className="emoji-cell"
            role="gridcell"
            id={`row-${start + i}`}
            aria-label={cell.id}
            aria-selected={i === selected}
            onClick={(e) => send('palette.activate', { i: start + i, twice: e.detail > 1 })}
            onContextMenu={(e) => {
              e.preventDefault();
              send('palette.actionsAt', { i: start + i });
            }}
          >
            {i === selected && <i className="halo" data-glyph={cell.title} />}
            <span>{cell.title}</span>
            {i === selected && <i className="halo ring" data-glyph={cell.title} />}
          </div>
        ))}
      </div>
    );
  },
  (a, b) => a.start === b.start && a.top === b.top && a.selected === b.selected && a.cells.length === b.cells.length && a.cells.every((c, i) => c.title === b.cells[i]!.title && c.id === b.cells[i]!.id),
);
