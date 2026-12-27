import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { t } from '../t';
import { bridge, send } from '../bridge';
import { Stage } from '../palette/ClipPreview';
import { Symbol } from '../Symbol';
import type { ClipStage, Look } from '../types';
import '../palette/palette.css';
import './quicklook.css';

interface Shown {
  id: number;
  title: string;
  stage: ClipStage;
}
const TITLE_BAR = 38;

/** One file in a window of its own, over a palette that stays where it is. */
export function QuickLook({ look }: { look: Look }) {
  const [shown, setShown] = useState<Shown | null>(null);
  useEffect(() => {
    const stop = bridge.listen((event, payload) => event === 'quicklook' && setShown(payload as Shown | null));
    void send('quicklook.ready');
    const keys = (e: KeyboardEvent) => {
      const closes = e.key === 'Escape' || e.key === ' ' || (e.ctrlKey && e.key.toLowerCase() === 'y');
      if (!closes || e.repeat) return;
      e.preventDefault();
      void send('quicklook.close');
    };
    window.addEventListener('keydown', keys, true);
    return () => {
      stop();
      window.removeEventListener('keydown', keys, true);
    };
  }, []);
  useEffect(() => {
    if (!shown) bridge.overlay?.({ width: 0, height: 0 });
  }, [shown === null]);
  return shown && <Panel key={shown.id} shown={shown} scale={look.scale} />;
}

function Panel({ shown, scale }: { shown: Shown; scale: number }) {
  const panel = useRef<HTMLElement>(null);
  const [size, setSize] = useState<{ width: number; height: number } | null>(() => (shown.stage.t === 'picture' ? null : room(shown.stage, scale)));
  useLayoutEffect(() => {
    if (!size) return;
    bridge.overlay?.({ ...size, radius: parseFloat(getComputedStyle(panel.current!).borderRadius) });
    panel.current!.focus();
  }, [size]);
  return (
    <main className="quicklook" ref={panel} tabIndex={-1} role="dialog" aria-label={shown.title} style={size ?? { visibility: 'hidden' }}>
      <header>
        <button aria-label={t('Close')} title="Esc" tabIndex={-1} onClick={() => send('quicklook.close')}>
          <Symbol name="xmark" weight={2.4} />
        </button>
        <h1>{shown.title}</h1>
      </header>
      <div className="quicklook-stage" data-kind={shown.stage.t}>
        {shown.stage.t === 'picture' ? (
          <Picture id={shown.stage.key} fitted={(w, h) => setSize(fit(w, h))} />
        ) : (
          <Stage stage={shown.stage} visible />
        )}
      </div>
    </main>
  );
}

/** Drawn at the screen's own resolution; the window takes the picture's shape once it is known. */
function Picture({ id, fitted }: { id: string; fitted: (w: number, h: number) => void }) {
  return (
    <img
      src={bridge.iconUrl(id, 2048)}
      alt=""
      draggable={false}
      onLoad={(e) => fitted(e.currentTarget.naturalWidth / devicePixelRatio, e.currentTarget.naturalHeight / devicePixelRatio)}
      onError={() => fitted(320, 240)}
    />
  );
}

const most = () => ({ width: Math.round(screen.availWidth * 0.7), height: Math.round(screen.availHeight * 0.8) });
function fit(w: number, h: number) {
  const limit = most();
  const scale = Math.min(1, limit.width / w, (limit.height - TITLE_BAR) / h);
  return { width: Math.max(320, Math.round(w * scale)), height: Math.max(240, Math.round(h * scale)) + TITLE_BAR };
}
function room(stage: ClipStage, scale: number) {
  const limit = most();
  const [w, h] = stage.t === 'media' ? (stage.audio ? [420, 260] : [840, 473]) : [760, 860];
  return { width: Math.min(limit.width, Math.round(w * scale)), height: Math.min(limit.height, Math.round(h * scale) + TITLE_BAR) };
}
