import { useState } from 'react';
import { bridge } from './bridge';
import { Symbol } from './Symbol';
import type { Icon } from './types';

/** An app's own icon, or a tinted tile shaped like one. */
export function IconView({ icon, points = 26 }: { icon: Icon; points?: number }) {
  switch (icon.t) {
    case 'tile':
      return (
        <span className="tile" data-tint={icon.tint}>
          <Symbol name={icon.symbol} weight={2.4} />
        </span>
      );
    case 'symbol':
      return <Symbol name={icon.symbol} />;
    case 'emoji':
      return <span className="emoji-icon">{icon.text}</span>;
    case 'color':
      return <span className="swatch" style={{ background: icon.css }} />;
    case 'file':
      return <FileIcon key={icon.key} id={icon.key} points={points} />;
  }
}

function FileIcon({ id, points }: { id: string; points: number }) {
  const [state, setState] = useState<'loading' | 'ready' | 'failed'>('loading');
  const pixels = Math.ceil((points * devicePixelRatio) / 16) * 16;
  return (
    <span className="file-icon" data-state={state}>
      {state !== 'failed' && (
        <img src={bridge.iconUrl(id, pixels)} alt="" draggable={false} onLoad={() => setState('ready')} onError={() => setState('failed')} />
      )}
    </span>
  );
}
