import { memo, useMemo } from 'react';
import { useWindowed } from '../palette/useWindowed';
import { ScrollArea } from '../ScrollArea';
import type { PaletteView } from '../types';
import { Extra, Header, presses } from './List';
import { css, Picture, useDark } from './Picture';
import type { Drawn, Item, Section, Shape } from './types';

interface Cells {
  width: number;
  tile: { width: number; height: number };
  inset: number;
  fills: boolean;
}
type Line = { top: number; height: number } & ({ header: Section; first: boolean } | { start: number; items: Item[]; cells: Cells });

const INSETS: Record<string, number> = { zero: 0, sm: 0.05, md: 0.15, lg: 0.25 };
const ratioOf = (aspect?: string) => {
  const [w, h = 1] = (aspect ?? '1').split('/').map(Number);
  const ratio = w! / h;
  return Number.isFinite(ratio) && ratio > 0 ? Math.min(Math.max(ratio, 0.25), 4) : 1;
};

export const columnsOf = (shape: Shape) => Math.min(Math.max(Math.round(shape?.columns ?? 5), 1), 8);
function layout(sections: Section[], px: (n: number) => number) {
  const lines: Line[] = [];
  const gap = px(8);
  const room = px(750) - 2 * px(16);
  let top = 0;
  let start = 0;
  for (const section of sections) {
    if (section.title || section.subtitle) {
      const first = !lines.length;
      const height = px(first ? 4 : 12) + px(14) + px(4);
      lines.push({ top, height, header: section, first });
      top += height;
    }
    const columns = columnsOf(section.shape);
    const width = (room - gap * (columns - 1)) / columns;
    const ratio = ratioOf(section.shape?.aspect);
    // One or two in a row would otherwise be taller than the panel.
    const high = Math.min(width / ratio, px(columns < 3 ? 240 : 120));
    const tile = { width: high * ratio, height: high };
    const cells = { width, tile, inset: Math.min(tile.width, tile.height) * (INSETS[section.shape?.inset ?? ''] ?? INSETS.md!), fills: section.shape?.fit === 'fill' };
    const line = Math.round(px(12) * 1.25);
    const small = Math.round(px(10) * 1.25);
    for (let i = 0; i < section.items.length; i += columns) {
      const items = section.items.slice(i, i + columns);
      const words = (items.some((c) => c.title || c.accessories?.length) ? line + px(2) : 0) + (items.some((c) => c.subtitle) ? small + px(2) : 0);
      const height = Math.ceil(tile.height + px(2) + words + gap);
      lines.push({ top, height, start: start + i, items, cells });
      top += height;
    }
    start += section.items.length;
  }
  return { lines, height: top };
}

export function Grid({ view, data, scale }: { view: PaletteView; data: Drawn; scale: number }) {
  const px = (n: number) => Math.round(n * scale);
  const { lines, height } = useMemo(() => layout(data.sections!, px), [data.sections, scale]);
  const insets = { top: px(46) + px(4), bottom: px(52) + px(8) };
  const holds = (l: Line) => 'items' in l && view.selection >= l.start && view.selection < l.start + l.items.length;
  const selected = lines.find(holds);
  const { scroller, shown } = useWindowed(view, lines, selected, selected === lines.find((l) => 'items' in l), insets);
  return (
    <ScrollArea key={data.screen} scroller={scroller} dissolve={{ top: px(78), bottom: px(80) }}>
      <div className="results" role="grid" id="results" style={{ height: height + insets.top + insets.bottom }}>
        {shown.map((l) =>
          'items' in l ? (
            <GridRow key={`r-${l.items[0]!.key}`} items={l.items} cells={l.cells} start={l.start} top={l.top + insets.top} selected={holds(l) ? view.selection - l.start : -1} />
          ) : (
            <Header key={`h-${l.top}`} section={l.header} first={l.first} top={l.top + insets.top} />
          ),
        )}
      </div>
    </ScrollArea>
  );
}

const GridRow = memo(
  function GridRow({ items, cells, start, top, selected }: { items: Item[]; cells: Cells; start: number; top: number; selected: number }) {
    const dark = useDark();
    const { width, tile, inset, fills } = cells;
    return (
      <div className="extension-cells" role="row" style={{ transform: `translateY(${top}px)` }}>
        {items.map((c, i) => (
          <div key={c.key} className="extension-cell" role="gridcell" id={`row-${start + i}`} aria-selected={i === selected} aria-label={[c.title, c.subtitle].filter(Boolean).join(', ') || c.tip} title={c.tip} style={{ width }} {...presses(start + i)}>
            <span className="extension-tile" style={{ width: tile.width, height: tile.height, padding: inset, '--glyph': `${Math.min(tile.width, tile.height) * 0.4}px` } as React.CSSProperties} data-symbol={c.icon?.icon ? true : undefined}>
              {c.icon ? <Picture picture={c.icon} points={Math.max(tile.width, tile.height)} fills={fills} /> : c.colour && <i style={{ background: css(c.colour, dark) }} />}
            </span>
            {(c.title || !!c.accessories?.length) && (
              <span className="extension-cell-title">
                <span>{c.title}</span>
                {c.accessories?.map((a, n) => <Extra key={n} accessory={a} />)}
              </span>
            )}
            {c.subtitle && <small>{c.subtitle}</small>}
          </div>
        ))}
      </div>
    );
  },
  (a, b) => a.start === b.start && a.top === b.top && a.selected === b.selected && JSON.stringify([a.items, a.cells]) === JSON.stringify([b.items, b.cells]),
);
