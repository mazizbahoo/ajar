import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge } from '../bridge';
import { t } from '../t';
import type { Look } from '../types';
import { bars, BARS } from './wave';
import './dictation.css';

/** Mirrors `sync_dictation` in `crates/app/src/dictation/mod.rs`. */
type View = { isTranscribing: boolean } | null;

/** A capsule that moves with the voice, and with its own light while the words are found. */
export function Dictation({ look }: { look: Look }) {
  const [view, setView] = useState<View>(null);
  const box = useRef<HTMLDivElement>(null);
  const levels = useRef<number[]>([]);
  const isTranscribing = view?.isTranscribing ?? false;
  const draw = (progress: number | null) =>
    bars(levels.current, progress).forEach((bar, i) => {
      const el = box.current?.children[i] as HTMLElement | undefined;
      if (el) Object.assign(el.style, { height: `calc(${bar.height}px * var(--scale))`, opacity: bar.opacity });
    });
  useEffect(
    () =>
      bridge.listen((event, payload) => {
        if (event === 'dictation') setView(payload as View);
        if (event !== 'levels') return;
        levels.current = payload as number[];
        if (!box.current?.dataset.transcribing) draw(null);
      }),
    [],
  );
  const isUp = view !== null;
  useLayoutEffect(() => {
    if (!isUp) {
      levels.current = [];
      return bridge.overlay?.({ width: 0, height: 0 });
    }
    draw(null);
    const el = box.current!;
    bridge.overlay?.({ width: el.offsetWidth, height: el.offsetHeight, radius: el.offsetHeight / 2 });
  }, [isUp]);
  useEffect(() => {
    if (!isTranscribing) return;
    if (!look.animations) return draw(0.5);
    const step = () => draw((performance.now() / 1200) % 1);
    step();
    const timer = setInterval(step, 1000 / 30);
    return () => clearInterval(timer);
  }, [isTranscribing, look.animations]);
  if (!view) return null;
  return (
    <div className="dictation" ref={box} role="img" aria-label={isTranscribing ? t('Transcribing dictation') : t('Dictation listening')} data-transcribing={isTranscribing || undefined}>
      {Array.from({ length: BARS }, (_, i) => (
        <i key={i} />
      ))}
    </div>
  );
}
