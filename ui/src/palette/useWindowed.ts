import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { disarmHover } from '../hover';
import type { PaletteView } from '../types';

export interface Placed {
  top: number;
  height: number;
}
const OVERSCAN = 240;

/** Every line has a stated height, so a list of thousands draws only what is on screen. */
export function useWindowed<L extends Placed>(view: PaletteView, lines: L[], selected: L | undefined, atOrigin: boolean, insets: { top: number; bottom: number }) {
  const scroller = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState({ from: 0, to: 800 });
  const track = () => {
    const el = scroller.current;
    if (!el) return;
    const from = el.scrollTop - insets.top;
    const next = { from: Math.floor(from / OVERSCAN) * OVERSCAN - OVERSCAN, to: Math.ceil((from + el.clientHeight) / OVERSCAN) * OVERSCAN + OVERSCAN };
    setRange((r) => (r.from === next.from && r.to === next.to ? r : next));
  };
  const filled = lines.length > 0;
  useEffect(() => {
    const el = scroller.current;
    el?.addEventListener('scroll', track, { passive: true });
    return () => el?.removeEventListener('scroll', track);
  }, [filled]);

  // The core says when to follow: a pointer's own selection never moves the list.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    disarmHover();
    if (!selected || atOrigin) {
      el.scrollTop = 0;
    } else {
      const above = selected.top;
      const below = selected.top + selected.height + insets.top + insets.bottom - el.clientHeight;
      if (el.scrollTop > above) el.scrollTop = above;
      else if (el.scrollTop < below) el.scrollTop = below;
    }
    track();
  }, [view.tokens.follow, view.tokens.reset, lines]);

  return { scroller, shown: lines.filter((l) => l.top + l.height >= range.from && l.top <= range.to) };
}
