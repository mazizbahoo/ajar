import { useEffect, useState, type CSSProperties } from 'react';
import { send } from '../bridge';
import { Symbol } from '../Symbol';
import type { PaletteView } from '../types';

/** A capsule its buttons bead off, once the window has arrived. */
export function CompactBar({ view }: { view: PaletteView }) {
  const [revealed, setRevealed] = useState(false);
  useEffect(() => {
    if (view.visible) {
      const frame = requestAnimationFrame(() => setRevealed(true));
      return () => cancelAnimationFrame(frame);
    }
    // Parked only once the window has faded, so leaving fades it whole.
    const timer = setTimeout(() => setRevealed(false), 300);
    return () => clearTimeout(timer);
  }, [view.visible]);
  return (
    <div className="compact-bar" data-revealed={revealed || undefined} style={{ '--count': view.bar.length } as CSSProperties}>
      <div className="capsule" />
      {view.bar.map((command, i) => (
        <button
          key={command.id}
          className="bead"
          style={{ '--i': i } as CSSProperties}
          title={command.title}
          aria-label={command.title}
          data-selected={view.barSelection === i || undefined}
          tabIndex={-1}
          onPointerDown={(e) => e.preventDefault()}
          onClick={() => send('palette.bar', { id: command.id })}
        >
          <Symbol name={command.symbol} />
        </button>
      ))}
    </div>
  );
}
