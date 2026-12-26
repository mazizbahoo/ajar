import { useEffect, useRef, useState } from 'react';
import { Symbol } from '../Symbol';
import { CardContent } from '../widgets/CardContent';
import type { Content } from '../widgets/types';
import { act, One } from './Controls';
import type { Line } from './types';

export interface Sample {
  content: Content;
  span?: number;
  title?: string;
  added?: boolean;
  purpose?: string;
}
export interface City {
  query: string;
  busy: boolean;
  matches: [string, string][];
  highlight: number;
  failed: string | null;
  prompt: string;
  clear: string;
  cancel: string | null;
}

const Card = ({ card, added }: { card: Sample; added?: boolean }) => (
  <div className="widget-card" data-added={added || undefined} style={{ gridColumn: card.span && `span ${card.span}` }} aria-hidden inert>
    <div className="widget-content">
      <CardContent content={card.content} act={() => {}} />
    </div>
  </div>
);

/** The row as it will stand. */
export function Strip({ line }: { line: Line }) {
  return (
    <div className="settings-line" data-kind="strip" data-faint={line.faint || undefined}>
      <div className="widget-strip">
        {line.cards!.map((c, i) => (
          <Card key={i} card={c} />
        ))}
      </div>
    </div>
  );
}

export function Gallery({ line }: { line: Line }) {
  return (
    <div className="settings-line" data-kind="gallery">
      {line.cards!.map((c, i) => (
        <section key={c.title} aria-label={c.title}>
          <Card card={c} added={c.added} />
          <div className="settings-gallery-name">
            {c.added && <Symbol name="checkmark.circle.fill" size={14} />}
            <strong>{c.title}</strong>
            <One control={line.controls[i]!} line={line} />
          </div>
          <small>{c.purpose}</small>
        </section>
      ))}
    </div>
  );
}

export function CityPicker({ line }: { line: Line }) {
  const c = line.city!;
  const [text, setText] = useState(c.query);
  const field = useRef<HTMLInputElement>(null);
  const tell = (what: string, more?: object) => act(line.controls[0]!, { act: what, ...more });
  const type = (text: string) => {
    setText(text);
    tell('query', { text });
  };
  useEffect(() => {
    // Someone who pressed Change City goes on to type one.
    if (c.cancel) field.current?.focus();
  }, []);
  const keys = (e: React.KeyboardEvent) => {
    const by = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    if (by && c.matches.length) tell('step', { by });
    else if (e.key === 'Enter') tell('submit');
    else if (e.key === 'Escape') {
      setText('');
      tell('cancel');
    } else return;
    e.preventDefault();
  };
  return (
    <>
      <div className="settings-line" data-kind="filter">
        <Symbol name="magnifyingglass" size={13} />
        <input ref={field} value={text} placeholder={c.prompt} aria-label={c.prompt} spellCheck={false} onChange={(e) => type(e.target.value)} onKeyDown={keys} />
        {c.busy && <Symbol name="progress.indicator" size={14} />}
        {text && (
          <button
            aria-label={c.clear}
            title={c.clear}
            onClick={() => {
              type('');
              field.current?.focus();
            }}
          >
            <Symbol name="xmark.circle.fill" size={13} />
          </button>
        )}
        {c.cancel && (
          <button className="settings-button" onClick={() => tell('cancel')}>
            {c.cancel}
          </button>
        )}
      </div>
      {c.failed && (
        <div className="settings-line" data-kind="note">
          {c.failed}
        </div>
      )}
      {c.matches.length > 0 && (
        <div className="settings-line" data-kind="cities" role="listbox">
          {c.matches.map(([city, region], index) => (
            <button key={index} role="option" aria-selected={index === c.highlight} onClick={() => tell('choose', { index })} onPointerMove={() => index !== c.highlight && tell('light', { index })}>
              <Symbol name="mappin.and.ellipse" size={13} />
              <strong>{city}</strong>
              <span>{region}</span>
              {index === c.highlight && <Symbol name="return" size={13} />}
            </button>
          ))}
        </div>
      )}
    </>
  );
}
