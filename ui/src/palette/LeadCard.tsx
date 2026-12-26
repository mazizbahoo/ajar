import { send } from '../bridge';
import { Symbol } from '../Symbol';
import type { CalcCard, ColorCard, Runs } from '../types';

/** A card is its padding and one line, with room for the badges and a gap to what follows. */
export function cardHeight(card: CalcCard | ColorCard, px: (n: number) => number): number {
  const badged = card.kind === 'color' || card.leftBadge || card.rightBadge;
  return 2 * px(28) + px(card.left ? 27 : 16) + (badged ? px(8) + px(13) + 2 * px(2) : 0) + px(4);
}

export function LeadCard({ card, index, top, selected }: { card: CalcCard | ColorCard; index: number; top: number; selected: boolean }) {
  return (
    <div
      className="lead-card"
      role="option"
      id={`row-${index}`}
      aria-selected={selected}
      style={{ transform: `translateY(${top}px)` }}
      onClick={() => send('palette.activate', { i: index })}
      onContextMenu={(e) => {
        e.preventDefault();
        send('palette.actionsAt', { i: index });
      }}
    >
      {card.kind === 'color' ? <ColorBody card={card} /> : <CalcBody card={card} />}
    </div>
  );
}

function Column({ runs, badge, strong }: { runs: Runs; badge?: string | null; strong?: boolean }) {
  // The original shrinks a long line to six tenths before it cuts it.
  const length = runs.reduce((n, [text]) => n + text.length, 0);
  return (
    <div className="card-column">
      <span className="card-text" data-strong={strong || undefined} style={{ '--shrink': Math.min(1, Math.max(0.6, 25 / length)) } as React.CSSProperties}>
        {runs.map(([text, dim], i) => (dim ? <i key={i}>{text}</i> : text))}
      </span>
      {badge && <span className="card-badge">{badge}</span>}
    </div>
  );
}

function CalcBody({ card }: { card: CalcCard }) {
  return (
    <>
      {card.left && card.right ? (
        <>
          <Column runs={card.left} badge={card.leftBadge} />
          <Symbol name="arrow.right" weight={2.4} />
          <Column runs={card.right} badge={card.rightBadge} strong />
        </>
      ) : (
        <span className="card-message">
          <Symbol name={card.loading ? 'progress.indicator' : 'exclamationmark.triangle'} />
          {card.message}
        </span>
      )}
      {card.rates && (
        <span className="card-rates" data-dated={card.rates.dated || undefined}>
          {card.rates.note}
          <button
            title={card.rates.help}
            aria-label={card.rates.help}
            data-refreshing={card.rates.refreshing || undefined}
            tabIndex={-1}
            onClick={(e) => {
              e.stopPropagation();
              void send('palette.refreshRates');
            }}
          >
            <Symbol name="arrow.clockwise" />
          </button>
        </span>
      )}
    </>
  );
}

function ColorBody({ card }: { card: ColorCard }) {
  return (
    <>
      <Column runs={card.left} badge={card.leftBadge} />
      <Symbol name="arrow.right" weight={2.4} />
      <div className="card-column card-swatch">
        <span style={{ '--color': card.css } as React.CSSProperties} />
      </div>
    </>
  );
}
