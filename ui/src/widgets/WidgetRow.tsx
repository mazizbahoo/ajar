import { memo, useEffect, useRef, useSyncExternalStore } from 'react';
import { send } from '../bridge';
import { Symbol } from '../Symbol';
import { CardContent } from './CardContent';
import type { WidgetCard } from './types';

let cards: WidgetCard[] = [];
const readers = new Set<() => void>();
/** The cards change every second and the results don't, so they stand apart from the palette's own view. */
export function setWidgets(next: WidgetCard[]) {
  cards = next;
  readers.forEach((r) => r());
}
const subscribe = (reader: () => void) => {
  readers.add(reader);
  return () => void readers.delete(reader);
};

export function WidgetRow({ selected, top }: { selected?: string; top?: number }) {
  const shown = useSyncExternalStore(subscribe, () => cards);
  const row = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let seen: boolean | undefined;
    const tell = (on: boolean) => {
      if (seen !== on) void send('palette.widgetsSeen', { on });
      seen = on;
    };
    const watch = new IntersectionObserver(([e]) => e && document.visibilityState === 'visible' && tell(e.intersectionRatio >= 0.05), { threshold: 0.05 });
    watch.observe(row.current!);
    return () => {
      watch.disconnect();
      tell(false);
    };
  }, []);
  return (
    <div ref={row} id="row-0" role="option" aria-selected={selected !== undefined} className="widget-row" style={top === undefined ? undefined : { transform: `translateY(${top}px)` }}>
      {shown.map((c) => (
        <Card key={c.kind} card={c} selected={c.kind === selected} />
      ))}
    </div>
  );
}

const Card = memo(
  function Card({ card, selected }: { card: WidgetCard; selected: boolean }) {
    const act = (act: string, value?: string | number) => void send('palette.widget', { kind: card.kind, act, value });
    return (
      <section
        className="widget-card"
        aria-label={card.title}
        data-kind={card.kind}
        data-selected={selected || undefined}
        style={{ gridColumn: `span ${card.span}` }}
        onContextMenu={(e) => {
          e.preventDefault();
          act('actions');
        }}
      >
        <div className="widget-content">
          <CardContent content={card.content} act={act} />
        </div>
        {card.pages > 1 && <Pager card={card} turn={(by) => act('page', by)} />}
      </section>
    );
  },
  (a, b) => a.selected === b.selected && JSON.stringify(a.card) === JSON.stringify(b.card),
);

function Pager({ card, turn }: { card: WidgetCard; turn: (by: number) => void }) {
  return (
    <div className="widget-pager" aria-label={`${card.page + 1} / ${card.pages}`}>
      <button title={card.words[0]} aria-label={card.words[0]} tabIndex={-1} onClick={() => turn(-1)}>
        <Symbol name="chevron.up" size="calc(9px * var(--scale))" weight={2.6} />
      </button>
      <button title={card.words[1]} aria-label={card.words[1]} tabIndex={-1} onClick={() => turn(1)}>
        <Symbol name="chevron.down" size="calc(9px * var(--scale))" weight={2.6} />
      </button>
      <span aria-hidden>
        {Array.from({ length: card.pages }, (_, i) => (
          <i key={i} data-on={i === card.page || undefined} />
        ))}
      </span>
    </div>
  );
}
