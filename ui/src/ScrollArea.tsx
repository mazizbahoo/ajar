import { useEffect, useLayoutEffect, useRef, type PointerEvent, type ReactNode, type RefObject } from 'react';

const MIN_THUMB = 28;

interface Props {
  children: ReactNode;
  /** Heights the floating bars cover, so rows dissolve beneath them instead of ending there. */
  dissolve?: { top: number; bottom: number };
  scroller?: RefObject<HTMLDivElement | null>;
  className?: string;
}

/** A scroll view with the thin fading scrollbar, and the edge dissolve when bars float over it. */
export function ScrollArea({ children, dissolve, scroller, className = '' }: Props) {
  const own = useRef<HTMLDivElement>(null);
  const view = scroller ?? own;
  const bar = useRef<HTMLDivElement>(null);
  const thumb = useRef<HTMLDivElement>(null);
  const hide = useRef(0);

  // Written straight to the elements: a scroll must never go through React.
  const measure = () => {
    const el = view.current;
    if (!el || !thumb.current || !bar.current) return;
    const { scrollTop, scrollHeight, clientHeight } = el;
    const scrollable = scrollHeight > clientHeight + 1;
    bar.current.dataset.scrollable = String(scrollable);
    // Where it may run is the stylesheet's: clear of rounded corners, and never from edge to edge.
    const track = bar.current.clientHeight;
    const height = Math.min(track, Math.max(MIN_THUMB, (track * clientHeight) / scrollHeight));
    const travel = Math.max(1, scrollHeight - clientHeight);
    thumb.current.style.height = `${height}px`;
    thumb.current.style.transform = `translateY(${(scrollTop / travel) * (track - height)}px)`;
    if (dissolve) {
      const ease = (distance: number, band: number, floor: number) => 1 - (1 - floor) * Math.min(Math.max(distance, 0) / band, 1);
      el.style.setProperty('--top-alpha', String(scrollable ? ease(scrollTop, dissolve.top, 0.15) : 1));
      el.style.setProperty('--bottom-alpha', String(scrollable ? ease(travel - scrollTop, dissolve.bottom, 0.25) : 1));
      el.toggleAttribute('data-dissolve', scrollable);
    }
  };
  useLayoutEffect(measure);
  useEffect(() => {
    const el = view.current;
    if (!el) return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    if (el.firstElementChild) observer.observe(el.firstElementChild);
    return () => observer.disconnect();
  }, []);

  const scrolled = () => {
    measure();
    const el = bar.current;
    if (!el) return;
    el.dataset.scrolling = 'true';
    clearTimeout(hide.current);
    hide.current = window.setTimeout(() => (el.dataset.scrolling = 'false'), 800);
  };
  const drag = (down: PointerEvent<HTMLDivElement>) => {
    const el = view.current!;
    const from = { y: down.clientY, top: el.scrollTop };
    const track = bar.current!.clientHeight - thumb.current!.offsetHeight;
    down.currentTarget.setPointerCapture(down.pointerId);
    down.preventDefault();
    bar.current!.dataset.dragging = 'true';
    const target = down.currentTarget;
    const move = (e: globalThis.PointerEvent) => {
      el.scrollTop = from.top + ((e.clientY - from.y) / track) * (el.scrollHeight - el.clientHeight);
    };
    const up = () => {
      target.removeEventListener('pointermove', move);
      delete bar.current?.dataset.dragging;
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('pointerup', up, { once: true });
  };
  return (
    <div className={`scroll-area ${className}`}>
      <div
        className="scroller"
        ref={view}
        onScroll={scrolled}
        style={dissolve && ({ '--top-fade': `${dissolve.top}px`, '--bottom-fade': `${dissolve.bottom}px` } as React.CSSProperties)}
      >
        <div className="scroll-content">{children}</div>
      </div>
      <div className="scrollbar" ref={bar}>
        <div className="thumb" ref={thumb} onPointerDown={drag} />
      </div>
    </div>
  );
}
