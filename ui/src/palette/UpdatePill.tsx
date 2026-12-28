import type { CSSProperties } from 'react';
import { send } from '../bridge';
import { Symbol } from '../Symbol';
import type { UpdatePill as Pill } from '../types';

/** A newer version of the app: what it is, how far it has come, and the one thing to do about it. */
export function UpdatePill({ pill }: { pill: Pill | null }) {
  if (!pill) return null;
  const { glyph } = pill;
  return (
    <div className="update-pill glass" data-tone={pill.tone} role="status">
      {glyph === 'spinner' ? (
        <i className="update-spinner" />
      ) : 'ring' in glyph ? (
        <svg className="update-ring" viewBox="0 0 16 16" aria-hidden style={{ '--part': glyph.ring } as CSSProperties}>
          <circle cx="8" cy="8" r="6" />
          <circle cx="8" cy="8" r="6" pathLength={1} />
        </svg>
      ) : (
        <Symbol name={glyph.symbol} />
      )}
      <span>{pill.title}</span>
      {pill.detail && <span className="update-detail">{pill.detail}</span>}
      {pill.action && (
        <button className="bar-button" tabIndex={-1} onClick={() => send('palette.update')}>
          {pill.action}
        </button>
      )}
      <button className="update-close" aria-label={pill.close} title={pill.close} tabIndex={-1} onClick={() => send('palette.updateLater')}>
        <Symbol name="xmark" />
      </button>
    </div>
  );
}
