import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { Symbol } from '../Symbol';
import './hud.css';

interface Message {
  tone: 'success' | 'danger' | 'neutral' | 'progress';
  message: string;
  /** A labelled button beside the words. */
  action?: string;
  /** Pressing the pill stops the work it reports. */
  cancels?: boolean;
}
type Audio = { audio: 'output'; level: number; muted: boolean; symbol: string; text: string } | { audio: 'microphone'; muted: boolean; symbol: string; text: string };
type Shown = Message | Audio | { gone: true };

const symbols = { success: 'checkmark', danger: 'exclamationmark', neutral: 'info', progress: 'progress.indicator' };
const dwell = (s: Shown) => ('audio' in s ? 1600 : 'tone' in s ? (s.tone === 'progress' ? Infinity : s.action ? 6000 : 2400) : 0);

/** One readout at a time: a new one replaces the last and starts its stay again. */
export function Hud() {
  const [shown, setShown] = useState<Shown | null>(null);
  const [leaving, setLeaving] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(
    () =>
      bridge.listen((event, payload) => {
        if (event !== 'hud') return;
        const next = payload as Shown;
        setLeaving(false);
        setShown((last) => ('gone' in next ? last && { ...last, ...next } : next));
      }),
    [],
  );
  useLayoutEffect(() => {
    const el = box.current;
    if (!shown || !el) return;
    const audio = 'audio' in shown;
    const stay = 'gone' in shown ? 0 : dwell(shown);
    if (stay)
      bridge.overlay?.({
        width: el.offsetWidth,
        height: el.offsetHeight,
        radius: audio ? parseFloat(getComputedStyle(el).borderRadius) : el.offsetHeight / 2,
        raised: audio,
        interactive: !audio && Boolean((shown as Message).action || (shown as Message).cancels),
      });
    if (stay === Infinity) return;
    const leave = setTimeout(() => {
      setLeaving(true);
      bridge.overlay?.({ width: -1, height: 0 });
    }, stay);
    const gone = setTimeout(() => {
      setShown(null);
      bridge.overlay?.({ width: 0, height: 0 });
    }, stay + 200);
    return () => {
      clearTimeout(leave);
      clearTimeout(gone);
    };
  }, [shown]);
  if (!shown) return null;
  if ('audio' in shown) return <VolumeBox state={shown} box={box} leaving={leaving} />;
  if (!('tone' in shown)) return null;
  const cancel = shown.cancels ? () => void send('hud.cancel') : undefined;
  return (
    <div className="hud" ref={box} data-tone={shown.tone} data-cancels={shown.cancels || undefined} data-leaving={leaving || undefined} role="status" onClick={cancel}>
      <span className="hud-mark">
        <Symbol name={symbols[shown.tone]} weight={2.4} />
        {shown.cancels && <Symbol name="xmark" weight={2.4} />}
      </span>
      <span className="hud-text">{shown.message}</span>
      {shown.action && (
        <button className="hud-action" onClick={() => void send('hud.action')}>
          {shown.action}
        </button>
      )}
    </div>
  );
}

function VolumeBox({ state, box, leaving }: { state: Audio; box: React.RefObject<HTMLDivElement | null>; leaving: boolean }) {
  return (
    <div className="volume-hud" ref={box} data-leaving={leaving || undefined} data-off={(state.audio === 'microphone' && state.muted) || undefined} role="status">
      <Symbol name={state.symbol} />
      {state.audio === 'output' ? (
        <div className="volume-level" data-muted={state.muted || undefined}>
          <i style={{ '--level': state.muted ? 0 : state.level } as React.CSSProperties} />
          <span>{state.text}</span>
        </div>
      ) : (
        <span>{state.text}</span>
      )}
    </div>
  );
}
