import { lazy, Suspense, useState } from 'react';
import { bridge } from './bridge';
import { Symbol } from './Symbol';
import type { Icon } from './types';

/** With the table of Raycast's icons, which only extensions need. */
const Drawn = lazy(() => import('./extensions/Picture').then((m) => ({ default: m.Picture })));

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
      return <Swatch css={icon.css} />;
    case 'plain':
      return <PlainTile symbol={icon.symbol} />;
    case 'picture':
      return <Picture key={icon.key} id={icon.key} symbol={icon.symbol} points={points} />;
    case 'preview':
      return <img className="picture" src={icon.url} alt="" draggable={false} />;
    case 'brand':
      return <Brand name={icon.name} />;
    case 'drawn':
      return (
        <Suspense>
          <Drawn picture={icon.picture} points={points} />
        </Suspense>
      );
    case 'file':
      return <FileIcon key={icon.key} id={icon.key} points={points} />;
  }
}

/** The marks of the companies behind the models; see NOTICE.md. */
const brands = import.meta.glob<string>('./brands/*.svg', { eager: true, query: '?url', import: 'default' });
function Brand({ name }: { name: string }) {
  const url = brands[`./brands/${name}.svg`];
  return url ? <span className="brand-mark" style={{ '--mark': `url("${url}")` } as React.CSSProperties} /> : <Symbol name="sparkles" />;
}

/** A colour over the checkerboard that makes its transparency visible. */
export function Swatch({ css }: { css: string }) {
  return <span className="swatch" style={{ '--swatch': css } as React.CSSProperties} />;
}
function PlainTile({ symbol }: { symbol: string }) {
  return (
    <span className="tile plain">
      <Symbol name={symbol} weight={2.2} />
    </span>
  );
}
function Picture({ id, symbol, points }: { id: string; symbol: string; points: number }) {
  const [ready, setReady] = useState(false);
  return (
    <>
      <img className="picture" hidden={!ready} src={bridge.iconUrl(id, Math.ceil(points * devicePixelRatio))} alt="" draggable={false} onLoad={() => setReady(true)} />
      {!ready && <PlainTile symbol={symbol} />}
    </>
  );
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
