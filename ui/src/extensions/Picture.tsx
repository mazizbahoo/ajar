import { useState, useSyncExternalStore } from 'react';
import { bridge } from '../bridge';
import { glyphs, icons } from './icons.gen';
import type { Colour, Picture as Drawing, Source } from './types';
import './picture.css';

/** The theme on the root, for the pictures and colours an extension gives once for each. */
const watch = (tell: () => void) => {
  const seen = new MutationObserver(tell);
  seen.observe(document.documentElement, { attributeFilter: ['data-theme'] });
  return () => seen.disconnect();
};
export const useDark = () => useSyncExternalStore(watch, () => document.documentElement.dataset.theme === 'dark');

/** A name of `Color`, or any colour CSS knows. */
export function css(colour: Colour | undefined, dark: boolean): string | undefined {
  if (!colour) return undefined;
  const c = typeof colour === 'string' ? colour : dark ? colour.dark : colour.light;
  const own = /^raycast-([a-z-]+)$/.exec(c)?.[1];
  if (own) return `var(--extension-${own})`;
  return CSS.supports('color', c) ? c : undefined;
}

const pixels = (points: number) => Math.ceil((points * devicePixelRatio) / 16) * 16;
export const addressOf = (source: string, points: number) => (/^data:/i.test(source) ? source : bridge.iconUrl(`ext:${source}`, pixels(points)));

interface Props {
  picture: Drawing;
  /** The side it is drawn at, for the files whose icon Windows makes. */
  points: number;
  /** One of the built-in icons on a plate, as the app's own rows have them. */
  tile?: boolean;
  /** Fills its box and is cut, instead of fitting in. */
  fills?: boolean;
}
/** Anything an extension names as a picture. Its box is as large as what stands around it. */
export function Picture({ picture: p, points, tile, fills }: Props) {
  const dark = useDark();
  const main: Source = (dark && p.dark) || p;
  const [failed, setFailed] = useState<string | undefined>();
  const [ready, setReady] = useState<string | undefined>();
  const named = (s: Source) => s.url ?? s.file ?? s.of;
  const source = failed !== undefined && failed === named(main) ? (p.fallback ?? {}) : main;
  const tint = css(p.tint, dark);
  const common = { className: 'drawn', 'data-mask': p.mask?.toLowerCase(), style: { '--tint': tint } as React.CSSProperties };
  if (source.icon) {
    const name = source.icon.replace(/-16$/, '');
    const number = /^number-(\d\d)$/.exec(name)?.[1];
    const shape = glyphs[icons[name] ?? ''];
    return (
      <span {...common} data-tile={(tile && !tint) || undefined}>
        {number ? <b>{+number}</b> : shape && (
          <svg className="symbol" data-glyph={name} viewBox="0 0 256 256" fill="currentColor" aria-hidden>
            <path d={shape[(tile && !tint) || name.endsWith('-filled') ? 1 : 0]} />
          </svg>
        )}
      </span>
    );
  }
  if (source.text) {
    return (
      <span {...common}>
        <span className="drawn-text">{source.text}</span>
      </span>
    );
  }
  const name = named(source);
  if (!name) return <span {...common} />;
  const url = addressOf(name, points);
  // A tinted picture is only its shape, in that colour.
  return (
    <span {...common} data-loading={ready !== name || undefined}>
      <img key={name} src={url} hidden={ready !== name} data-shape={tint ? true : undefined} data-fills={fills || undefined} alt="" draggable={false} onLoad={() => setReady(name)} onError={() => setFailed(name)} />
      {tint && ready === name && <i style={{ maskImage: `url(${JSON.stringify(url)})` }} />}
    </span>
  );
}
