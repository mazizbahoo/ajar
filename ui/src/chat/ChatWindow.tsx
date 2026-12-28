import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { latin } from '../palette/keys';
import { Symbol } from '../Symbol';
import { t } from '../t';
import type { Icon, Look, MenuItem } from '../types';
import { ChatMenu } from './ChatMenu';
import { Composer } from './Composer';
import { hear, useChat } from './model';
import { Sidebar } from './Sidebar';
import { Choices, EmptyChat, Transcript, type Find } from './Transcript';
import './window.css';

/** Mirrors `crates/app/src/chat_window.rs`. */
export interface SidebarRow {
  id: string;
  title: string;
  answering: boolean;
  pinned: boolean;
  selected: boolean;
  rename: { text: string; prompt: string } | null;
}
export interface SidebarView {
  sections: { title: string; rows: SidebarRow[] }[];
  empty: { title: string; detail: string; symbol: string } | null;
  query: string;
  shown: boolean;
  width: number;
}
export interface Context {
  fill: number;
  isOver: boolean;
  usage: { tokens: number; window: number | null; input: number; cached: number | null; output: number; thinking: number | null; cost: number | null } | null;
  model: string;
  history: string;
  budget: string;
  sent: number;
  total: number;
  files: number;
  bytes: string;
  prompt: boolean;
  search: boolean;
  servers: number;
}
export interface ChatMenuView {
  anchor: string;
  row: string | null;
  depth: number;
  items: MenuItem[];
}
/** Mirrors `chat_dictation` in `crates/app/src/dictation/mod.rs`. */
export interface Mic {
  hasModel: boolean;
  phase: 'listening' | 'transcribing' | null;
}
export interface WindowView {
  /** Only while Dictation is on. */
  dictation: Mic | null;
  title: string;
  session: string;
  sidebar: SidebarView;
  empty: { message: string | null } | null;
  notice: string | null;
  draft: string;
  /** Moves when the core put another text in the field than was typed. */
  epoch: number;
  server: string | null;
  attached: { id: string; name: string; symbol: string; preview: string | null }[];
  streaming: boolean;
  searches: boolean;
  preset: { title: string; symbol: string; changes: boolean } | null;
  model: { title: string; icon: Icon };
  reasoning: string | null;
  context: Context;
  suggestions: string[];
  menu: ChatMenuView | null;
  attachHelp: string;
}

/** AI Chat: every saved chat, and the one that is open. */
export function ChatWindow(_: { look: Look }) {
  const [view, setView] = useState<WindowView | null>(null);
  const [isDropping, setDropping] = useState(false);
  const [query, setQuery] = useState('');
  const [current, setCurrent] = useState(0);
  const [count, setCount] = useState(0);
  const field = useRef<HTMLInputElement>(null);
  const chat = useChat('window');
  const latest = useRef({ view, count });
  latest.current = { view, count };
  const step = (by: number) => setCurrent((n) => (latest.current.count ? (n + by + latest.current.count) % latest.current.count : 0));
  const search = () => field.current?.select();

  useEffect(() => {
    const stop = bridge.listen((event, payload) => {
      if (event === 'chat') hear(payload);
      else if (event === 'window') setView(payload as WindowView);
      else if (event === 'find') setTimeout(search);
      else if (event === 'dragging') setDropping(payload as boolean);
    });
    void send('chat.ready');
    const keys = (e: KeyboardEvent) => {
      if (e.repeat || e.isComposing || e.defaultPrevented) return;
      const now = latest.current.view;
      const chord = `${e.ctrlKey ? 'ctrl ' : ''}${e.altKey ? 'alt ' : ''}${e.shiftKey ? 'shift ' : ''}${latin(e).toLowerCase()}`;
      const act = {
        'ctrl b': () => send('chat.sidebar', { shown: !now?.sidebar.shown }),
        'ctrl tab': () => send('chat.adjacent', { step: 1 }),
        'ctrl shift tab': () => send('chat.adjacent', { step: -1 }),
        'ctrl f': search,
        'ctrl g': () => step(1),
        'ctrl shift g': () => step(-1),
        'ctrl k': () => send('chat.menu', { anchor: 'actions' }),
        'ctrl n': () => send('chat.new'),
        'ctrl r': () => !now?.streaming && !now?.empty && send('chat.regenerate'),
        'ctrl shift c': () => send('chat.copyLast'),
        'ctrl .': () => now?.streaming && send('chat.stop'),
        'ctrl alt ,': () => send('chat.settings'),
        escape: () => send('chat.close'),
      }[chord];
      if (!act) return;
      e.preventDefault();
      act();
    };
    const pasted = (e: ClipboardEvent) => {
      const { files, types } = e.clipboardData!;
      // The fields that search and rename take a paste as text, whatever there is.
      if (e.target instanceof HTMLInputElement || !files.length || types.includes('text/plain')) return;
      e.preventDefault();
      void send('chat.paste');
    };
    window.addEventListener('keydown', keys);
    window.addEventListener('paste', pasted);
    return () => {
      stop();
      window.removeEventListener('keydown', keys);
      window.removeEventListener('paste', pasted);
    };
  }, []);
  const needle = query.trim();
  const find = useMemo<Find | undefined>(() => (needle ? { query: needle, current, found: setCount } : undefined), [needle, current]);
  useLayoutEffect(() => setCurrent(0), [needle]);
  const [hasCard, setCard] = useState(false);
  if (!view) return null;
  const { sidebar } = view;
  const tools = <Tools shown={sidebar.shown} />;
  return (
    <main className="chat" style={{ '--sidebar': `${sidebar.width}px` } as React.CSSProperties}>
      {sidebar.shown && <Sidebar view={sidebar} tools={tools} />}
      <section className="chat-detail">
        <header>
          {!sidebar.shown && tools}
          <h1>{view.title}</h1>
          <label className="chat-search" title={t('Find in Chat  Ctrl F')}>
            <Symbol name="magnifyingglass" size={13} />
            <input
              ref={field}
              value={query}
              placeholder={t('Find in Chat')}
              aria-label={t('Find in Chat')}
              spellCheck={false}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') step(e.shiftKey ? -1 : 1);
                else if (e.key === 'Escape') {
                  setQuery('');
                  document.querySelector<HTMLElement>('.composer textarea')?.focus();
                } else return;
                e.preventDefault();
              }}
            />
            {query && <ClearButton label={t('Clear search')} onClick={() => setQuery('')} />}
          </label>
          <button className="chat-tool" data-menu="actions" title={t('Actions  Ctrl K')} aria-label={t('Actions')} onClick={() => send('chat.menu', { anchor: 'actions' })}>
            <Symbol name="slider.horizontal.3" size={16} />
          </button>
        </header>
        <div className="chat-content">
          {view.empty ? <EmptyChat message={view.empty.message} /> : chat?.session === view.session && <Transcript key={chat.session} chat={chat} surface="window" find={find} scale={1} />}
          {find && !view.empty && <Counter position={count ? Math.min(current, count - 1) + 1 : 0} count={count} step={step} />}
          <ContextCard context={view.context} shown={hasCard} />
        </div>
        <div className="chat-foot">
          {view.suggestions.length > 0 && !view.draft && <Choices all={view.suggestions} />}
          <Composer view={view} onContext={setCard} />
        </div>
        {isDropping && <div className="chat-drop" />}
      </section>
      {view.menu && <ChatMenu key={`${view.menu.anchor} ${view.menu.row}`} menu={view.menu} />}
    </main>
  );
}

function Tools({ shown }: { shown: boolean }) {
  return (
    <div className="chat-tools">
      <button className="chat-tool" title={t('Show or Hide Sidebar  Ctrl B')} aria-label={t('Sidebar')} aria-pressed={shown} onClick={() => send('chat.sidebar', { shown: !shown })}>
        <Symbol name="sidebar.left" size={16} />
      </button>
      <button className="chat-tool" title={t('New Chat  Ctrl N')} aria-label={t('New Chat')} onClick={() => send('chat.new')}>
        <Symbol name="square.and.pencil" size={16} />
      </button>
    </div>
  );
}
export function ClearButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button className="chat-clear" tabIndex={-1} aria-label={label} onClick={onClick}>
      <Symbol name="xmark.circle.fill" size={13} />
    </button>
  );
}

function Counter({ position, count, step }: { position: number; count: number; step: (by: number) => void }) {
  return (
    <div className="chat-counter glass" role="status">
      <span>{count ? t('%@ of %@', position, count) : t('No matches')}</span>
      <button disabled={!count} title={t('Previous Match  Ctrl Shift G')} aria-label={t('Previous Match  Ctrl Shift G')} onClick={() => step(-1)}>
        <Symbol name="chevron.up" size={12} />
      </button>
      <button disabled={!count} title={t('Next Match  Ctrl G')} aria-label={t('Next Match  Ctrl G')} onClick={() => step(1)}>
        <Symbol name="chevron.down" size={12} />
      </button>
    </div>
  );
}

const number = (n: number, options?: Intl.NumberFormatOptions) => n.toLocaleString(document.documentElement.lang || undefined, options);
export const percent = (fill: number) => number(fill, { style: 'percent', maximumFractionDigits: 0 });
export const tint = (fill: number) => (fill >= 1 ? 'full' : fill >= 0.8 ? 'high' : undefined);

/** What the next message takes along, and what the last one took. */
function ContextCard({ context: c, shown }: { context: Context; shown: boolean }) {
  const u = c.usage;
  const onOff = (on: boolean) => (on ? t('On') : t('Off'));
  const rows: [string, string][] = u
    ? [
        [t('In context'), u.window ? t('%@ of %@', number(u.tokens), number(u.window, { notation: 'compact' })) : number(u.tokens)],
        [t('Input'), u.cached ? t('%@ · %@ cached', number(u.input), number(u.cached)) : number(u.input)],
        [t('Output'), u.thinking ? t('%@ · %@ thinking', number(u.output), number(u.thinking)) : number(u.output)],
      ]
    : [[t('Last reply'), t('Not reported yet')]];
  if (u?.cost != null) rows.push([t('Cost'), number(u.cost, { style: 'currency', currency: 'USD', minimumSignificantDigits: 2, maximumSignificantDigits: 2 })]);
  const next: [string, string][] = [
    [t('Model'), c.model],
    [t('History'), t('%@ of %@', c.history, c.budget)],
    [t('Messages'), t('%@ of %@', c.sent, c.total)],
    ...(c.files ? [[t('Attached'), `${c.files} · ${c.bytes}`] as [string, string]] : []),
    [t('System prompt'), onOff(c.prompt)],
    [t('Web search'), onOff(c.search)],
    [t('MCP servers'), c.servers ? t('%@ in reach', c.servers) : t('None')],
  ];
  const group = (title: string, all: [string, string][]) => (
    <>
      <h3>{title}</h3>
      {all.map(([label, value]) => (
        <div key={label}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </>
  );
  return (
    <div className="context-place">
      <aside className="context-card" data-shown={shown || undefined} data-tint={tint(c.fill)} aria-hidden={!shown}>
        <h2>
          {t('Context')}
          <b>{percent(c.fill)}</b>
        </h2>
        <div className="context-bar">
          <i style={{ width: `${Math.min(c.fill, 1) * 100}%` }} />
        </div>
        {c.isOver && <p>{t('The oldest messages are no longer sent to the model.')}</p>}
        <dl>
          {group(t('Tokens'), rows)}
          {group(t('Next message'), next)}
        </dl>
      </aside>
    </div>
  );
}
