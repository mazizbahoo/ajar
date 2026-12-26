// Adapted from Rooms (MIT) by Sara Gordić: https://github.com/saragordic/rooms/blob/main/LICENSE
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge } from '../bridge';
import { IconView } from '../IconView';
import type { Icon } from '../types';
import './preview.css';

/** Corner and size, in the screen's own pixels. */
type Frame = [[number, number], [number, number]];
interface Card {
  id: string;
  frame: Frame;
  /** Of its display. */
  scale: number;
  app: string;
  title: string;
  icon: Icon | null;
}
interface Shown {
  displays: { frame: Frame; scale: number }[];
  /** From back to front. */
  cards: Card[];
  /** The palette, which icons stay out from under. */
  avoid?: Frame;
}
type Leaves = { leaves: 'settle' | 'exit' };

const EXIT = 180;

/** The room to be, one card for each window, under the palette and over the desktop. */
export function Preview() {
  const [shown, setShown] = useState<Shown | null>(null);
  const [leaving, setLeaving] = useState<Leaves['leaves'] | null>(null);
  const [gone, setGone] = useState<Card[]>([]);
  const last = useRef<Card[]>([]);
  useEffect(
    () =>
      bridge.listen((event, payload) => {
        if (event !== 'preview') return;
        if ('leaves' in (payload as object)) return setLeaving((payload as Leaves).leaves);
        const next = payload as Shown;
        setLeaving(null);
        setShown(next);
        // A card that has no place any more fades where it was.
        const left = last.current.filter((c) => !next.cards.some((n) => n.id === c.id));
        last.current = next.cards;
        setGone(left);
      }),
    [],
  );
  useEffect(() => {
    if (!gone.length) return;
    const t = setTimeout(() => setGone([]), EXIT);
    return () => clearTimeout(t);
  }, [gone]);
  useLayoutEffect(() => {
    if (shown && !leaving) bridge.overlay?.({ width: 1, height: 1 });
  }, [shown, leaving]);
  useEffect(() => {
    if (!leaving) return;
    const still = document.documentElement.hasAttribute('data-still');
    const seconds = still ? 0 : leaving === 'settle' ? 0.25 : EXIT / 1000;
    bridge.overlay?.({ width: -1, height: 0, seconds });
    const t = setTimeout(() => {
      last.current = [];
      setShown(null);
      setGone([]);
      setLeaving(null);
      bridge.overlay?.({ width: 0, height: 0 });
    }, seconds * 1000);
    return () => clearTimeout(t);
  }, [leaving]);
  if (!shown) return null;
  // This window covers every display, and speaks in points of the one it was made on.
  const left = Math.min(...shown.displays.map((d) => d.frame[0][0]));
  const top = Math.min(...shown.displays.map((d) => d.frame[0][1]));
  const place = ([[x, y], [w, h]]: Frame): Box => {
    const p = (v: number) => v / devicePixelRatio;
    return { x: p(x - left), y: p(y - top), w: p(w), h: p(h) };
  };
  const avoid = shown.avoid && place(shown.avoid);
  const card = (c: Card, isGone: boolean, i: number) => (
    <PreviewCard key={c.id} card={c} box={place(c.frame)} unit={c.scale / devicePixelRatio} avoid={avoid} isGone={isGone} order={i} />
  );
  // Kept in one fixed order, for a card that changes its place in the page would not glide.
  const all = [...shown.cards.map((c, i) => ({ c, i, isGone: false })), ...gone.map((c, i) => ({ c, i, isGone: true }))];
  return (
    <div className="room-preview" data-leaving={leaving || undefined} aria-hidden>
      {shown.displays.map((d) => {
        const b = place(d.frame);
        return <i className="room-dim" key={`${b.x},${b.y}`} style={{ left: b.x, top: b.y, width: b.w, height: b.h }} />;
      })}
      {all.sort((a, b) => a.c.id.localeCompare(b.c.id)).map(({ c, i, isGone }) => card(c, isGone, i))}
    </div>
  );
}

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

function PreviewCard({ card, box, unit, avoid, isGone, order }: { card: Card; box: Box; unit: number; avoid?: Box; isGone: boolean; order: number }) {
  const [w, h] = [box.w / unit, box.h / unit];
  const side = w > 320 && h > 320 ? 96 : 64;
  return (
    <div
      className="room-card"
      data-gone={isGone || undefined}
      style={{ left: box.x, top: box.y, width: box.w, height: box.h, zIndex: order + 1, '--scale': unit } as React.CSSProperties}
    >
      <div className="room-card-bar">
        <span className="room-card-dots">
          <i />
          <i />
          <i />
        </span>
        <b>{card.app}</b>
        {card.title && <span className="room-card-title">{`—  ${card.title}`}</span>}
      </div>
      {card.icon && h >= 160 && (
        <span className="room-card-icon" style={{ '--side': side, '--y': 40 + center(box, unit, side, avoid) } as React.CSSProperties}>
          <IconView icon={card.icon} points={side} />
        </span>
      )}
    </div>
  );
}

/** Down from the title bar to the middle, or to the middle of the larger part the palette leaves uncovered. */
function center(box: Box, unit: number, side: number, avoid?: Box): number {
  const bar = 40;
  const [w, h] = [box.w / unit, box.h / unit - bar];
  if (!avoid) return h / 2;
  const [x0, y0] = [(avoid.x - box.x) / unit, (avoid.y - box.y) / unit];
  const [x1, y1] = [x0 + avoid.w / unit, y0 + avoid.h / unit];
  const covers = y1 > bar && y0 < bar + h && x1 > (w - side) / 2 && x0 < (w + side) / 2;
  if (!covers) return h / 2;
  const above = Math.max(0, y0 - bar);
  const below = Math.max(0, bar + h - y1);
  return above >= below ? above / 2 : h - below / 2;
}
