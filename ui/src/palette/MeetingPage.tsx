import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { MeetingPage } from '../types';
import './meeting.css';

/** Everything known about one meeting, to read and copy from. */
export function MeetingDetails({ meeting: m, scale }: { meeting: MeetingPage; scale: number }) {
  const px = (value: number) => Math.round(value * scale);
  return (
    <ScrollArea dissolve={{ top: px(78), bottom: px(80) }}>
      <article className="meeting-page">
        <header>
          <Symbol name={m.symbol} />
          <div className="meeting-words">
            <h1>{m.title}</h1>
            <span className="meeting-says">
              {m.color && <i className="color-dot" style={{ background: m.color }} />}
              <span>{m.says}</span>
            </span>
          </div>
        </header>
        {m.location && (
          <p className="meeting-line">
            <Symbol name="mappin.and.ellipse" />
            <span>{m.location}</span>
          </p>
        )}
        {m.attendees.length > 0 && (
          <section>
            <h2>{m.words.attendees}</h2>
            {m.attendees.map((a, i) => (
              <p key={i} className="meeting-line">
                <span data-tone={a.tone} title={a.says} role="img" aria-label={a.says}>
                  <Symbol name={a.symbol} />
                </span>
                <span>{a.name}</span>
                {a.role && <small>{a.role}</small>}
              </p>
            ))}
          </section>
        )}
        {m.notes && (
          <section>
            <h2>{m.words.notes}</h2>
            <p className="meeting-notes">{m.notes}</p>
          </section>
        )}
      </article>
    </ScrollArea>
  );
}
