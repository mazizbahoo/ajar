import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge } from '../bridge';
import { Symbol } from '../Symbol';
import './hud.css';

interface Message {
  tone: 'success' | 'danger' | 'neutral' | 'progress';
  message: string;
}
const DWELL = 2400;
const symbols = { success: 'checkmark', danger: 'exclamationmark', neutral: 'info', progress: 'progress.indicator' };

/** One readout at a time: a new one replaces the last and starts its stay again. */
export function Hud() {
  const [shown, setShown] = useState<Message | null>(null);
  const [leaving, setLeaving] = useState(false);
  const pill = useRef<HTMLDivElement>(null);
  useEffect(
    () =>
      bridge.listen((event, payload) => {
        if (event !== 'hud') return;
        setLeaving(false);
        setShown(payload as Message);
      }),
    [],
  );
  useLayoutEffect(() => {
    if (!shown || !pill.current) return;
    bridge.overlay?.(pill.current.offsetWidth, pill.current.offsetHeight);
    if (shown.tone === 'progress') return;
    const leave = setTimeout(() => {
      setLeaving(true);
      bridge.overlay?.(-1, 0);
    }, DWELL);
    const gone = setTimeout(() => {
      setShown(null);
      bridge.overlay?.(0, 0);
    }, DWELL + 200);
    return () => {
      clearTimeout(leave);
      clearTimeout(gone);
    };
  }, [shown]);
  if (!shown) return null;
  return (
    <div className="hud" ref={pill} data-tone={shown.tone} data-leaving={leaving || undefined} role="status">
      <span className="hud-mark">
        <Symbol name={symbols[shown.tone]} weight={2.4} />
      </span>
      <span className="hud-text">{shown.message}</span>
    </div>
  );
}
