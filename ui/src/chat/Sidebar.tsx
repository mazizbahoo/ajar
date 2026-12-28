import { useRef, useState, type ReactNode } from 'react';
import { send } from '../bridge';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import { t } from '../t';
import { ClearButton, type SidebarRow, type SidebarView } from './ChatWindow';

export function Sidebar({ view, tools }: { view: SidebarView; tools: ReactNode }) {
  const [query, setQuery] = useState(view.query);
  const filter = (text: string) => {
    setQuery(text);
    void send('chat.filter', { text });
  };
  const keys = (e: React.KeyboardEvent) => {
    if (e.defaultPrevented) return;
    const open = view.sections.flatMap((s) => s.rows).find((r) => r.selected);
    if (e.key === 'Escape' && query) filter('');
    else if (e.target instanceof HTMLInputElement) return;
    else if (e.key === 'Delete' && open) void send('chat.delete', { id: open.id });
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') void send('chat.adjacent', { step: e.key === 'ArrowDown' ? 1 : -1 });
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  return (
    <nav className="chat-sidebar" onKeyDown={keys}>
      <header>{tools}</header>
      <label className="chat-search glass">
        <Symbol name="magnifyingglass" size={13} />
        <input value={query} placeholder={t('Search')} aria-label={t('Search chats')} spellCheck={false} onChange={(e) => filter(e.target.value)} />
        {query && <ClearButton label={t('Clear search')} onClick={() => filter('')} />}
      </label>
      {view.empty ? (
        <div className="chat-none">
          <Symbol name={view.empty.symbol} size={30} weight={1.5} />
          <b>{view.empty.title}</b>
          <p>{view.empty.detail}</p>
        </div>
      ) : (
        <ScrollArea className="chat-list">
          <div tabIndex={0} role="listbox" aria-label={t('Chats')}>
            {view.sections.map((s) => (
              <section key={s.title}>
                <h2>{s.title}</h2>
                {s.rows.map((r) => (
                  <Row key={r.id} row={r} />
                ))}
              </section>
            ))}
          </div>
        </ScrollArea>
      )}
      <Edge width={view.width} />
    </nav>
  );
}

function Row({ row: r }: { row: SidebarRow }) {
  if (r.rename) return <Rename id={r.id} {...r.rename} />;
  return (
    <div
      className="chat-row"
      role="option"
      aria-selected={r.selected}
      title={r.title}
      data-row={r.id}
      onClick={() => !r.selected && send('chat.select', { id: r.id })}
      onContextMenu={(e) => {
        e.currentTarget.dataset.at = `${e.clientX} ${e.clientY}`;
        void send('chat.menu', { anchor: 'row', id: r.id });
      }}
    >
      <span>{r.title}</span>
      {r.answering ? <i className="spinner" data-mini role="img" aria-label={t('Answering')} /> : r.pinned && <Symbol name="pin.fill" size={10} />}
    </div>
  );
}
function Rename({ id, text, prompt }: { id: string; text: string; prompt: string }) {
  const done = (text: string | null) => send('chat.rename', { id, text });
  return (
    <div className="chat-row" data-renames>
      <input
        autoFocus
        defaultValue={text}
        placeholder={prompt}
        aria-label={t('Chat name')}
        spellCheck={false}
        onFocus={(e) => e.currentTarget.select()}
        onBlur={(e) => done(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing || (e.key !== 'Enter' && e.key !== 'Escape')) return;
          e.preventDefault();
          e.stopPropagation();
          void done(e.key === 'Enter' ? e.currentTarget.value : null);
        }}
      />
    </div>
  );
}

/** The sidebar's edge, by which it is made wider. */
function Edge({ width }: { width: number }) {
  const from = useRef<{ x: number; width: number }>(null);
  const at = (x: number) => Math.min(Math.max(from.current!.width + x - from.current!.x, 240), 340);
  return (
    <div
      className="chat-edge"
      onPointerDown={(e) => {
        from.current = { x: e.clientX, width };
        e.currentTarget.setPointerCapture(e.pointerId);
        e.preventDefault();
      }}
      onPointerMove={(e) => from.current && e.currentTarget.closest<HTMLElement>('.chat')!.style.setProperty('--sidebar', `${at(e.clientX)}px`)}
      onPointerUp={(e) => {
        if (from.current) void send('chat.sidebar', { width: at(e.clientX) });
        from.current = null;
      }}
    />
  );
}
