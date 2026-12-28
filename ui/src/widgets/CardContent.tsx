import { Fragment, useEffect, useState } from 'react';
import { bridge } from '../bridge';
import { IconView } from '../IconView';
import { Symbol } from '../Symbol';
import type { Content, GraphLine, HourView, UsageView } from './types';
import './widgets.css';

type Of<K extends Content['k']> = Extract<Content, { k: K }>;
/** What was pressed on a card. */
export type Act = (act: string, value?: string | number) => void;
const px = (n: number) => `calc(${n}px * var(--scale))`;

export function CardContent({ content: c, act }: { content: Content; act: Act }) {
  switch (c.k) {
    case 'status':
      return <Status c={c} act={act} />;
    case 'weather':
      return <Weather c={c} act={act} />;
    case 'clocks':
      return (
        <Columns items={c.rows} rows={3}>
          {(r) => (
            <button key={r.id} className="widget-clock" title={r.help} tabIndex={-1} onClick={() => act('zone', r.id)}>
              <span className="dim">{r.name}</span>
              <span className="spacer" />
              {r.day && <small className="dim">{r.day}</small>}
              <b>{r.time}</b>
            </button>
          )}
        </Columns>
      );
    case 'recent':
      return (
        <Columns items={c.rows} rows={2}>
          {(r) => (
            <button key={r.id} className="widget-recent" title={r.title} tabIndex={-1} data-of={c.act} aria-label={r.says ? `${r.says[1]} · ${r.title}` : undefined} onClick={() => act(c.act, r.id)}>
              <Symbol name={r.says?.[0] ?? c.symbol} size={px(13)} />
              <span className="cut">{r.title}</span>
              <span className="spacer" />
              {c.dated && <Ago at={r.at} />}
            </button>
          )}
        </Columns>
      );
    case 'agenda':
      return (
        <Columns items={c.rows} rows={2}>
          {(r) => (
            <button key={r.id} className="widget-meeting" title={r.title} tabIndex={-1} data-narrow={c.narrow || undefined} onClick={() => act('meeting', r.id)}>
              <i className="calendar-bar" style={{ background: r.color ?? undefined }} />
              <span>
                <small className="dim">
                  {r.at}
                  {r.pill && <span data-soon={r.soon || undefined}>{r.pill}</span>}
                </small>
                <span className="cut">{r.title}</span>
              </span>
            </button>
          )}
        </Columns>
      );
    case 'usage':
      return (
        <button className="widget-usage" tabIndex={-1} onClick={() => act('activate')}>
          {c.listed ? (
            <Columns items={c.rows} rows={2}>
              {(r) => (
                <span key={r.id} className="widget-usage-row" title={r.help} data-level={r.level}>
                  <UsageMark of={r} />
                  <span className="cut">{r.title}</span>
                  <span className="spacer" />
                  <b>{r.percent}</b>
                </span>
              )}
            </Columns>
          ) : (
            c.rows.map((r) => (
              <span key={r.id} className="widget-usage-gauge" title={r.help} data-level={r.level}>
                <span className="widget-ring">
                  <svg viewBox="0 0 32 32" aria-hidden>
                    <circle cx="16" cy="16" r="14.75" />
                    {r.fraction > 0 && <circle className="on" cx="16" cy="16" r="14.75" pathLength="1" strokeDasharray={`${r.fraction} 1`} />}
                  </svg>
                  <UsageMark of={r} />
                </span>
                <span>
                  <b className="cut">{c.rows.length === 1 ? r.used : r.percent}</b>
                  <small className="dim cut">{r.title}</small>
                </span>
              </span>
            ))
          )}
        </button>
      );
    case 'player':
      return <Player c={c} act={act} />;
    case 'graph':
      return (
        <button className="widget-graph" tabIndex={-1} onClick={() => act('activate')}>
          <span className="widget-legend">{c.of === 'network' ? <Rates c={c} /> : <Load c={c} />}</span>
          <Graph lines={c.lines} mirrored={c.of === 'network'} />
        </button>
      );
    case 'example':
      return (
        <span className="widget-example">
          <span className="widget-tile">
            <IconView icon={c.icon} />
          </span>
          <span>
            <b className="cut">{c.title}</b>
            <span className="dim cut">{c.detail}</span>
          </span>
        </span>
      );
    case 'mini':
      return (
        <span className="widget-mini">
          <span className="widget-tile">
            <IconView icon={c.icon} />
          </span>
          <span className="cut">{c.title}</span>
        </span>
      );
  }
}

function UsageMark({ of }: { of: UsageView }) {
  return (
    <span className="widget-usage-mark">
      <IconView icon={of.icon} />
      {of.old && <Symbol name="exclamationmark.circle.fill" size={px(10)} />}
    </span>
  );
}

/** Fills one column after the other, with a line between them. */
function Columns<T>({ items, rows, children }: { items: T[]; rows: number; children: (item: T) => React.ReactNode }) {
  const starts = items.map((_, i) => i).filter((i) => i % rows === 0);
  return (
    <span className="widget-columns">
      {starts.map((start) => (
        <Fragment key={start}>
          {start > 0 && <hr />}
          <span>{items.slice(start, start + rows).map(children)}</span>
        </Fragment>
      ))}
    </span>
  );
}

function Status({ c, act }: { c: Of<'status'>; act: Act }) {
  const corner = c.icon && c.icon !== 'play' ? c.icon : null;
  return (
    <button className="widget-status" data-corner={corner ? true : undefined} title={`${c.title} · ${c.detail}`} tabIndex={-1} onClick={() => act('activate')}>
      {c.icon === 'play' && <Symbol name="play.circle.fill" size={px(21)} />}
      <span>
        <span className="dim cut">{c.title}</span>
        <span className="cut">{c.detail}</span>
      </span>
      {corner && (
        <span className="widget-corner">
          <IconView icon={corner} points={14} />
        </span>
      )}
    </button>
  );
}

function Weather({ c, act }: { c: Of<'weather'>; act: Act }) {
  const time = (h: HourView) => h.time && <small className="dim">{h.time}</small>;
  return (
    <button className="widget-weather" title={c.help} tabIndex={-1} onClick={() => act('activate')}>
      <span className="widget-now" data-sunny={c.sunny || undefined}>
        <Symbol name={c.first.symbol} size={px(27)} />
        <span>
          <span className="widget-city">
            <span className="cut">{c.city}</span>
            {c.failed && <Symbol name="exclamationmark.triangle.fill" size={px(11)} />}
          </span>
          <span className="widget-temperature">
            <b>{c.first.temperature}</b>
            {time(c.first)}
          </span>
        </span>
      </span>
      {c.hours.length > 0 && <hr />}
      {c.hours.map((h, i) => (
        <span key={i} className="widget-hour">
          {time(h)}
          <Symbol name={h.symbol} size={px(14)} />
          <small>{h.temperature}</small>
        </span>
      ))}
    </button>
  );
}

/** Tells the time on its own while it is seen; the core only says when the track changes. */
function useNow(every: number | null): number {
  const [now, setNow] = useState(() => Date.now() / 1000);
  useEffect(() => {
    if (every === null) return;
    const tick = () => document.visibilityState === 'visible' && setNow(Date.now() / 1000);
    tick();
    const timer = setInterval(tick, every * 1000);
    return () => clearInterval(timer);
  }, [every]);
  return every === null ? Date.now() / 1000 : now;
}

const UNITS: [string, number][] = [
  ['years', 31556952],
  ['months', 2629746],
  ['days', 86400],
  ['hours', 3600],
  ['minutes', 60],
  ['seconds', 1],
];
type Parts = Record<string, number>;
type DurationFormat = new (locale: string, options: { style: 'short' }) => { format(parts: Parts): string };
/** The two largest units, as in "2 hr, 5 min". */
function Ago({ at }: { at: number }) {
  const recent = Date.now() / 1000 - at < 3600;
  let left = Math.max(0, Math.floor(useNow(recent ? 1 : 60) - at));
  const first = Math.max(
    0,
    UNITS.findIndex(([, size]) => left >= size),
  );
  const parts: Parts = {};
  for (const [unit, size] of left ? UNITS.slice(first, first + 2) : UNITS.slice(-1)) {
    if (left >= size || !left) parts[unit] = Math.floor(left / size);
    left %= size;
  }
  const Format = (Intl as unknown as { DurationFormat?: DurationFormat }).DurationFormat;
  const text = Format
    ? new Format(document.documentElement.lang || 'en', {
        style: 'short',
      }).format(parts)
    : '';
  return <small className="dim">{text || (Format ? '0 sec' : '')}</small>;
}

function Player({ c, act }: { c: Of<'player'>; act: Act }) {
  const both = c.span >= 6;
  const glyph = c.playing ? 'pause.fill' : 'play.fill';
  const button = (command: string, symbol: string, size: number, title: string) => (
    <button className="widget-transport" title={title} aria-label={title} tabIndex={-1} onClick={() => act('player', command)}>
      <Symbol name={symbol} size={px(size)} />
    </button>
  );
  return (
    <span className="widget-player">
      {c.span > 3 && (c.toggle || c.previous || c.next) && (
        <span className="widget-transports">
          {both && c.previous && button('previous', 'backward.fill', 13, c.words.previous)}
          {c.toggle && button('toggle', glyph, 17, c.words.toggle)}
          {both && c.next && button('next', 'forward.fill', 13, c.words.next)}
        </span>
      )}
      <button className="widget-track" title={`${c.title} · ${c.artist}`} aria-label={[c.title, c.artist, c.words.toggle].join(' · ')} tabIndex={-1} onClick={() => act('player', 'toggle')}>
        <span>
          <span className="widget-artist">
            {c.span === 3 && c.toggle && <Symbol name={glyph} size={px(11)} />}
            <span className="dim cut">{c.artist}</span>
          </span>
          <b data-lines={c.span === 4 ? 2 : 1}>{c.title}</b>
          {both && c.duration > 0 && <Timeline c={c} />}
        </span>
        <span className="widget-art">{c.art ? <img src={bridge.iconUrl(c.art, Math.ceil(44 * devicePixelRatio))} alt="" draggable={false} /> : <IconView icon={c.icon} points={44} />}</span>
      </button>
    </span>
  );
}
function Timeline({ c }: { c: Of<'player'> }) {
  const now = useNow(c.playing ? 1 : null);
  const elapsed = Math.min(c.duration, Math.max(0, c.position + (c.playing ? (now - c.observed) * c.rate : 0)));
  const left = Math.round(c.duration - elapsed);
  return (
    <span className="widget-timeline">
      <i>
        <i style={{ width: `${(elapsed / c.duration) * 100}%` }} />
      </i>
      {c.span > 6 && (
        <small className="dim">
          {Math.floor(left / 60)}:{String(left % 60).padStart(2, '0')}
        </small>
      )}
    </span>
  );
}

function Rates({ c }: { c: Extract<Of<'graph'>, { of: 'network' }> }) {
  const rate = ([label, value]: [string, string], symbol: string, color: string) => (
    <span className="widget-rate" aria-label={`${label} ${value}`} data-color={color}>
      <Symbol name={symbol} size={px(11)} />
      {c.wide && <span className="dim">{label}</span>}
      {value}
    </span>
  );
  return (
    <>
      {rate(c.down, 'arrow.down', 'blue')}
      {rate(c.up, 'arrow.up', 'orange')}
    </>
  );
}
function Load({ c }: { c: Extract<Of<'graph'>, { of: 'cpu' | 'memory' }> }) {
  return (
    <>
      <span className="widget-rate dim">
        <Symbol name={c.symbol} size={px(12)} />
        {c.label}
      </span>
      <span className="widget-loads">
        {c.texts.map(([text, tone], i) => (
          <span key={i} className={tone}>
            {text}
          </span>
        ))}
      </span>
    </>
  );
}
/** Drawn in a square that is stretched to the card; the strokes keep their width. */
function Graph({ lines, mirrored }: { lines: GraphLine[]; mirrored: boolean }) {
  const base = mirrored ? 0.5 : 1;
  const at = (line: number, y: number) => (mirrored ? 0.5 + (line ? y : -y) / 2 : 1 - y);
  return (
    <span className="widget-chart" data-mirrored={mirrored || undefined} aria-hidden>
      <svg viewBox="0 0 1 1" preserveAspectRatio="none">
        {lines.map((line, n) => {
          const path = (run: [number, number][]) => run.map(([x, y]) => `${x} ${at(n, y).toFixed(4)}`).join('L');
          const last = line.runs.at(-1)?.at(-1);
          return (
            <g key={n} data-color={line.color}>
              {line.runs.map((run, i) => (
                <Fragment key={i}>
                  <path className="area" d={`M${run[0]![0]} ${base}L${path(run)}L${run.at(-1)![0]} ${base}Z`} />
                  <path className="line" d={`M${path(run)}`} />
                </Fragment>
              ))}
              {last && <path className="dot" d={`M${last[0]} ${at(n, last[1]).toFixed(4)}h0`} />}
            </g>
          );
        })}
      </svg>
    </span>
  );
}
