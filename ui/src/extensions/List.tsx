import { memo, useMemo } from 'react';
import { send } from '../bridge';
import { Middle } from '../Middle';
import { useWindowed } from '../palette/useWindowed';
import { ScrollArea } from '../ScrollArea';
import type { PaletteView } from '../types';
import { useDates } from './Extension';
import { css, Picture, useDark } from './Picture';
import type { Accessory, Colour, Drawn, Item, Section } from './types';

type Line = { top: number; height: number } & ({ header: Section; first: boolean } | { item: Item; index: number });

function layout(sections: Section[], stacks: boolean, px: (n: number) => number) {
  const lines: Line[] = [];
  const at: number[] = [];
  let top = 0;
  for (const section of sections) {
    if (section.title || section.subtitle) {
      const first = !lines.length;
      const height = px(first ? 4 : 12) + px(14) + px(4);
      lines.push({ top, height, header: section, first });
      top += height;
    }
    for (const item of section.items) {
      const height = px(stacks && item.subtitle ? 46 : 38);
      at.push(lines.length);
      lines.push({ top, height, item, index: at.length - 1 });
      top += height;
    }
  }
  return { lines, height: top, at };
}

export function List({ view, data, scale }: { view: PaletteView; data: Drawn; scale: number }) {
  const px = (n: number) => Math.round(n * scale);
  const stacks = !!data.showsDetail;
  const { lines, height, at } = useMemo(() => layout(data.sections!, stacks, px), [data.sections, stacks, scale]);
  const hasIcons = useMemo(() => data.sections!.some((s) => s.items.some((i) => i.icon)), [data.sections]);
  const insets = { top: px(46) + px(4), bottom: px(52) + px(8) };
  const { scroller, shown } = useWindowed(view, lines, lines[at[view.selection] ?? -1], view.selection === 0, insets);
  return (
    <ScrollArea key={data.screen} scroller={scroller} dissolve={{ top: px(78), bottom: px(80) }}>
      <div className="results" role="listbox" id="results" style={{ height: height + insets.top + insets.bottom }}>
        {shown.map((l) =>
          'item' in l ? (
            <Row key={l.item.key} item={l.item} index={l.index} top={l.top + insets.top} selected={l.index === view.selection} hasIcon={hasIcons} stacks={stacks} />
          ) : (
            <Header key={`h-${l.top}`} section={l.header} first={l.first} top={l.top + insets.top} />
          ),
        )}
      </div>
    </ScrollArea>
  );
}

export function Header({ section, first, top }: { section: Section; first: boolean; top: number }) {
  return (
    <div className="section-header" data-first={first || undefined} style={{ transform: `translateY(${top}px)` }}>
      {section.title && <span>{section.title}</span>}
      {section.subtitle && <span className="section-subtitle">{section.subtitle}</span>}
    </div>
  );
}

/** One press selects, a second one runs. */
export const presses = (index: number) => ({
  onClick: (e: React.MouseEvent) => void send('palette.activate', { i: index, twice: e.detail > 1 }),
  onContextMenu: (e: React.MouseEvent) => {
    e.preventDefault();
    void send('palette.actionsAt', { i: index });
  },
});

const Row = memo(
  function Row({ item, index, top, selected, hasIcon, stacks }: { item: Item; index: number; top: number; selected: boolean; hasIcon: boolean; stacks: boolean }) {
    const two = stacks && item.subtitle;
    return (
      <div className="row extension-row" data-two={two ? true : undefined} role="option" id={`row-${index}`} aria-selected={selected} title={item.tip} style={{ transform: `translateY(${top}px)` }} {...presses(index)}>
        {hasIcon && <span className="row-icon">{item.icon && <Picture picture={item.icon} points={26} tile />}</span>}
        <span className="extension-names">
          <span className="row-title">{item.title}</span>
          {item.subtitle && <span className="row-subtitle">{two ? <Middle text={item.subtitle} keep={14} /> : item.subtitle}</span>}
        </span>
        <span className="spacer" />
        {!!item.accessories?.length && (
          <span className="extension-accessories">
            {item.accessories.map((a, i) => (
              <Extra key={i} accessory={a} />
            ))}
          </span>
        )}
      </div>
    );
  },
  (a, b) => a.index === b.index && a.top === b.top && a.selected === b.selected && a.hasIcon === b.hasIcon && a.stacks === b.stacks && (a.item === b.item || JSON.stringify(a.item) === JSON.stringify(b.item)),
);

export function Extra({ accessory: a }: { accessory: Accessory }) {
  const dark = useDark();
  const dates = useDates();
  const text = a.date === undefined ? a.text : dates.short.format(a.date);
  const icon = a.icon && (
    <span className="extension-glyph">
      <Picture picture={a.icon} points={14} />
    </span>
  );
  const tip = a.tip ?? (a.date === undefined ? undefined : dates.whole.format(a.date));
  if (a.tag) return <Tag text={text} colour={a.colour} tip={tip} icon={icon} />;
  return (
    <span className="extension-extra" title={tip} style={{ color: css(a.colour, dark) }}>
      {icon}
      {text}
    </span>
  );
}
export function Tag({ text, colour, tip, icon }: { text?: string; colour?: Colour; tip?: string; icon?: React.ReactNode }) {
  const tint = css(colour, useDark());
  return (
    <span className="extension-tag" title={tip} style={{ '--tint': tint } as React.CSSProperties} data-tinted={tint ? true : undefined}>
      {icon}
      {text}
    </span>
  );
}
