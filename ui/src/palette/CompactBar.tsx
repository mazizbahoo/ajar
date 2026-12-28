import type { CSSProperties } from 'react';
import { send } from '../bridge';
import { Symbol } from '../Symbol';
import type { PaletteView } from '../types';

/** The search field, and a button for each pinned command beside it. */
export function CompactBar({ view }: { view: PaletteView }) {
  return (
    <div className="compact-bar" style={{ '--count': view.bar.length } as CSSProperties}>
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
