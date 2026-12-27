import { useEffect, useLayoutEffect, useMemo, useRef } from 'react';
import { send } from '../bridge';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { PaletteView } from '../types';
import { Detail } from './Detail';
import { Form } from './Form';
import { Grid } from './Grid';
import { List } from './List';
import { Picture } from './Picture';
import type { DetailData, Drawn, WordKey } from './types';
import './extension.css';

/** The screen of a running extension command, drawn by the app's own parts. */
export default function Extension({ view, data, detail, scale }: { view: PaletteView; data: Drawn; detail: { id: number; detail?: DetailData } | null; scale: number }) {
  const { kind, words } = data;
  const hasRows = data.sections?.some((s) => s.items.length);
  switch (kind) {
    case 'list':
      if (!hasRows) break;
      return (
        <>
          <Progress on={data.loading || detail?.detail?.loading} />
          <List view={view} data={data} scale={scale} />
          {data.showsDetail && (
            <div className="extension-beside">{detail?.detail && <Detail key={detail.id} screen={`${data.screen}/${detail.id}`} data={detail.detail} words={words} scale={scale} narrow />}</div>
          )}
        </>
      );
    case 'grid':
      if (!hasRows) break;
      return (
        <>
          <Progress on={data.loading} />
          <Grid view={view} data={data} scale={scale} />
        </>
      );
    case 'detail':
      if (!data.detail?.markdown?.trim() && !data.detail?.metadata?.length) break;
      return (
        <>
          <Progress on={data.loading} />
          <Detail key={data.screen} screen={`${data.screen}`} data={data.detail} words={words} scale={scale} keys={!view.menu} />
        </>
      );
    case 'form':
      return (
        <>
          <Progress on={data.loading} />
          <Form key={data.screen} view={view} data={data} scale={scale} />
        </>
      );
    case 'failed':
      return <Failure data={data} scale={scale} title={words.failed} />;
    case 'menu-bar':
      return null;
  }
  // Nothing at all is said until it is clear that it takes its time.
  return (
    <>
      <Progress on={data.loading} />
      <Empty data={data} words={words} />
    </>
  );
}

function Empty({ data, words }: { data: Drawn; words: Drawn['words'] }) {
  const { empty } = data;
  const title = empty?.title ?? (data.loading ? words.loading : data.kind === 'blank' ? '' : words.none);
  if (data.kind === 'blank' && !data.loading) return null;
  return (
    <div className="empty-results" data-late={(data.loading && !empty) || undefined}>
      {empty?.icon ? (
        <span className="extension-empty-icon">
          <Picture picture={empty.icon} points={64} />
        </span>
      ) : (
        <Symbol name="puzzlepiece.extension" size="calc(26px * var(--scale))" />
      )}
      <span>{title}</span>
      {empty?.text && <small>{empty.text}</small>}
    </div>
  );
}

function Failure({ data, scale, title }: { data: Drawn; scale: number; title: string }) {
  const px = (n: number) => Math.round(n * scale);
  return (
    <ScrollArea dissolve={{ top: px(78), bottom: px(80) }}>
      <div className="extension-failure">
        <Symbol name="exclamationmark.triangle" size="calc(26px * var(--scale))" />
        <strong>{title}</strong>
        <p>{data.message}</p>
        {data.stack && <pre>{data.stack}</pre>}
      </div>
    </ScrollArea>
  );
}

/** The thin line under the header while a command is at work. */
function Progress({ on }: { on?: boolean }) {
  return <div className="extension-progress" data-on={on || undefined} aria-hidden />;
}

/** Where each screen was scrolled to, so going back finds it as it was left. */
const offsets = new Map<string, number>();
export function useOffset(screen: string) {
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    el.scrollTop = offsets.get(screen) ?? 0;
    const note = () => {
      offsets.delete(screen);
      offsets.set(screen, el.scrollTop);
      if (offsets.size > 40) offsets.delete(offsets.keys().next().value!);
    };
    el.addEventListener('scroll', note, { passive: true });
    return () => el.removeEventListener('scroll', note);
  }, [screen]);
  return scroller;
}
/** With no rows to walk, the arrows move the text. */
export function useScrollKeys(scroller: React.RefObject<HTMLDivElement | null>, on: boolean) {
  useEffect(() => {
    if (!on) return;
    const keys = (e: KeyboardEvent) => {
      const el = scroller.current;
      if (!el || e.ctrlKey || e.altKey || e.shiftKey) return;
      const page = el.clientHeight * 0.75;
      const by = { ArrowDown: 48, ArrowUp: -48, PageDown: page, PageUp: -page }[e.key];
      if (by) el.scrollTop += by;
    };
    window.addEventListener('keydown', keys, true);
    return () => window.removeEventListener('keydown', keys, true);
  }, [on]);
}

export const useDates = () =>
  useMemo(() => {
    const lang = document.documentElement.lang || undefined;
    return { short: new Intl.DateTimeFormat(lang, { year: 'numeric', month: 'short', day: 'numeric' }), whole: new Intl.DateTimeFormat(lang, { dateStyle: 'full', timeStyle: 'short' }) };
  }, []);
export const openLink = (url: string) => void send('palette.form', { field: 'open', value: { node: 0, url } });
export type Words = Record<WordKey, string>;
