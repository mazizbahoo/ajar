import { lazy, Suspense, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { IconView } from '../IconView';
import { t } from '../t';
import { KeyCaps } from '../KeyCaps';
import { Symbol } from '../Symbol';
import type { Body, Detail, Look, PaletteView, QuickChat } from '../types';
import { ClipPreview } from './ClipPreview';
import { Arguments } from './Arguments';
import { CompactBar } from './CompactBar';
import { UpdatePill } from './UpdatePill';
import { installKeys } from './keys';
import { MenuLayer } from './PopoverMenu';
import { Definition } from './Definition';
import { MeetingDetails } from './MeetingPage';
import { Form } from './Form';
import { Grid } from './Grid';
import { Results } from './Results';
import { hear } from '../chat/model';
import { setWidgets, WidgetRow } from '../widgets/WidgetRow';
import type { WidgetCard } from '../widgets/types';
import './palette.css';

const Extension = lazy(() => import('../extensions/Extension'));
/** With all that draws a reply. */
const PaletteChat = lazy(() => import('../chat/PaletteChat'));

export function Palette({ look }: { look: Look }) {
  const [view, setView] = useState<PaletteView | null>(null);
  const latest = useRef<PaletteView | null>(null);

  useEffect(() => {
    let body: Body | undefined;
    let detail: Detail | null = null;
    const stop = bridge.listen((event, payload) => {
      if (event === 'widgets') setWidgets((payload as { cards: WidgetCard[] }).cards);
      if (event === 'chat') hear(payload);
      if (event !== 'palette') return;
      const next = payload as PaletteView;
      if (latest.current && next.rev < latest.current.rev) return;
      // The body travels only when it changed, so a keystroke in a menu stays small.
      body = next.body ?? body;
      if (next.detail !== undefined) detail = next.detail;
      latest.current = { ...next, body, detail };
      setView(latest.current);
    });
    void send('palette.ready');
    const keys = installKeys(() => latest.current);
    return () => {
      stop();
      keys();
    };
  }, []);

  if (!view) return null;
  const compact = view.presentation !== 'expanded';
  return (
    <>
    {/* The shadow's margin belongs to the window but not to the panel: a click there is a click outside. */}
    <div className="outside" onPointerDown={() => send('palette.blur')} />
    <main className="panel" data-presentation={view.presentation} data-visible={view.visible || undefined} data-mode={view.mode} onMouseDown={keepFocus}>
      {view.presentation === 'compactBar' ? <CompactBar view={view} /> : <div className="panel-ground" />}
      {view.presentation === 'compactWidgets' && <WidgetRow selected={view.widget ?? undefined} />}
      {!compact && view.body?.kind === 'list' && (
        <div className="content" data-split={view.detail ? true : undefined}>
          <Results view={view} sections={view.body.sections} empty={view.body.empty} scale={look.scale} />
          {view.detail?.kind === 'chat' && (
            <Suspense>
              <PaletteChat on="history" id={view.detail.id} scale={look.scale} />
            </Suspense>
          )}
          {view.detail && view.detail.kind !== 'extension' && view.detail.kind !== 'chat' && <ClipPreview detail={view.detail} visible={view.visible} />}
        </div>
      )}
      {!compact && view.body?.kind === 'grid' && (
        <div className="content">
          <Grid view={view} body={view.body} scale={look.scale} />
        </div>
      )}
      {!compact && view.body?.kind === 'page' && view.body.page === 'form' && (
        <div className="content">
          <Form key={view.body.data.id} data={view.body.data} focus={view.menu ? null : `${view.tokens.focus} ${view.visible}`} scale={look.scale} />
        </div>
      )}
      {!compact && view.body?.kind === 'page' && view.body.page === 'dictionary' && (
        <div className="content">
          <Definition key={view.body.data.term} entry={view.body.data} scale={look.scale} />
        </div>
      )}
      {!compact && view.body?.kind === 'page' && view.body.page === 'meeting' && (
        <div className="content">
          <MeetingDetails key={view.body.data.id} meeting={view.body.data} scale={look.scale} />
        </div>
      )}
      {!compact && view.body?.kind === 'page' && view.body.page === 'extension' && (
        <div className="content">
          <Suspense>
            <Extension view={view} data={view.body.data} detail={view.detail?.kind === 'extension' ? view.detail : null} scale={look.scale} />
          </Suspense>
        </div>
      )}
      {!compact && view.body?.kind === 'page' && view.body.page === 'chat' && (
        <div className="content">
          <Suspense>
            <PaletteChat on="quick" empty={view.body.data.empty} scale={look.scale} />
          </Suspense>
        </div>
      )}
      <Header view={view} compact={compact} />
      {!compact && <BottomBar view={view} />}
      <MenuLayer menu={view.menu} scale={look.scale} below={view.presentation === 'compactWidgets'} />
      <div className="dimming" data-on={view.dimmed || undefined} />
    </main>
    </>
  );
}

/** The keyboard belongs to the text fields: nothing else that is clicked, a player's buttons included, takes it. */
function keepFocus(e: React.MouseEvent) {
  if (!(e.target as Element).closest('input, textarea, [data-selectable], .clip-text, .definition, .meeting-page')) e.preventDefault();
}
/** Files and pictures are attached to a chat; words go into the field. */
function paste(e: React.ClipboardEvent, mode: string) {
  const { files, types } = e.clipboardData;
  if (!files.length || types.includes('text/plain') || (mode !== 'ai' && mode !== 'launcher')) return;
  e.preventDefault();
  void send(mode === 'ai' ? 'chat.paste' : 'palette.pasteFiles');
}
/** What a chat's line carries along. */
function ChatPills({ data: { server, attached } }: { data: QuickChat }) {
  if (!server && !attached) return null;
  return (
    <span className="chat-pills">
      {server && (
        <span className="chat-server" title={t("Offers only %@'s tools", server)}>
          <Symbol name="wrench.and.screwdriver" />
        </span>
      )}
      {attached && (
        <button className="chat-attached" data-menu="attachments" tabIndex={-1} title={attached.names} aria-label={t('Attached %@', attached.names)} onClick={() => send('palette.header', { id: 'attachments' })}>
          <Symbol name={attached.symbol} />
          {attached.more > 0 && <span>+{attached.more}</span>}
        </button>
      )}
    </span>
  );
}

function Header({ view, compact }: { view: PaletteView; compact: boolean }) {
  const field = useRef<HTMLInputElement>(null);
  const typing = useRef(0);
  const composing = useRef(false);
  const { tokens } = view;
  const type = (text: string) => {
    typing.current++;
    void send('palette.query', { text }).then(() => typing.current--);
  };
  useLayoutEffect(() => {
    const el = field.current;
    // While a keystroke is on its way, this view is older than what the field shows.
    if (el && !typing.current && el.value !== view.query) el.value = view.query;
  }, [tokens.rewrite, tokens.reset, view.visible, view.mode]);
  const { strip } = view;
  const inField = useRef(false);
  useLayoutEffect(() => {
    if (view.menu) return;
    if (strip?.focus) inField.current = true;
    else {
      field.current?.focus();
      // Coming back from a field, typing starts the search over.
      if (inField.current) field.current?.select();
      inField.current = false;
    }
  }, [tokens.focus, view.visible, view.menu === null, strip?.focus]);

  const selected = useRef(tokens.select);
  useLayoutEffect(() => {
    // What was typed before is kept, and the next letter replaces it.
    if (selected.current !== tokens.select) field.current?.select();
    selected.current = tokens.select;
  }, [tokens.select]);

  // Whatever no control takes moves the panel, and the field too while there is nothing in it to select.
  const drag = view.draggable
    ? (e: React.PointerEvent) => {
        const on = e.target as Element;
        const field = on instanceof HTMLInputElement && on.classList.contains('search') && on.value === '' && !composing.current;
        if (e.button === 0 && (on === e.currentTarget || on.closest('[data-handle]') || field)) bridge.startDrag?.();
      }
    : undefined;
  return (
    <header className="header" onPointerDown={drag} style={{ '--count': view.presentation === 'compactBar' ? view.bar.length : 0 } as React.CSSProperties}>
      {view.mode === 'launcher' ? (
        <span className="header-icon" data-handle>
          <Symbol name={view.symbol} />
        </span>
      ) : (
        <button className="header-icon header-back" title={view.backHelp} aria-label={view.backHelp} tabIndex={-1} onClick={() => send('palette.back')}>
          <Symbol name="chevron.left" />
        </button>
      )}
      <input
        ref={field}
        className="search"
        data-fits={strip?.afterQuery || undefined}
        onPaste={(e) => paste(e, view.mode)}
        onFocus={() => strip?.focus && send('palette.searchFocus')}
        type="text"
        role="combobox"
        aria-expanded={!compact}
        aria-controls="results"
        aria-activedescendant={compact ? undefined : `row-${view.selection}`}
        aria-label={view.placeholder}
        placeholder={view.placeholder}
        spellCheck={false}
        autoComplete="off"
        autoFocus
        hidden={view.hidesField}
        onCompositionStart={() => (composing.current = true)}
        onCompositionEnd={(e) => {
          composing.current = false;
          type(e.currentTarget.value);
        }}
        onInput={(e) => {
          // An input method keeps what it is still putting together.
          if (!(e.nativeEvent as InputEvent).isComposing) type(e.currentTarget.value);
        }}
        onKeyDown={(e) => {
          // Cleared here as well as in the core, so the next letter never joins the old query.
          if (e.key === 'Escape' && !view.menu && !e.nativeEvent.isComposing) e.currentTarget.value = '';
        }}
      />
      {strip && !compact && <Arguments key={`${strip.entry} ${tokens.reset}`} strip={strip} focused={view.menu ? null : strip.focus} token={`${tokens.focus} ${view.visible}`} />}
      {!compact && view.body?.kind === 'page' && view.body.page === 'chat' && <ChatPills data={view.body.data} />}
      {view.quickAiHint && (
        <button className="bar-button quick-ai" tabIndex={-1} onClick={() => send('palette.tab')}>
          Quick AI
          <KeyCaps caps={['Tab']} />
        </button>
      )}
      {!compact &&
        view.header.map((b) => (
          <button key={b.id} className="bar-button header-menu" title={b.help} data-open={b.open || undefined} tabIndex={-1} onClick={() => send('palette.header', { id: b.id })}>
            {b.icon && <IconView icon={b.icon} points={14} />}
            <span>{b.title}</span>
            <span className="chevron">
              <Symbol name="chevron.down" weight={2.6} />
            </span>
          </button>
        ))}
      {compact && <UpdatePill pill={view.update} />}
    </header>
  );
}

function BottomBar({ view }: { view: PaletteView }) {
  const { primary } = view;
  return (
    <footer className="bottom-bar" data-covered={view.menu?.anchor}>
      <button className="menu-circle glass" aria-label={t('Menu')} tabIndex={-1} onClick={() => send('palette.appMenu')}>
        <i />
        <i />
      </button>
      <UpdatePill pill={view.update} />
      {(primary || view.actions) && (
        <div className="action-group glass">
          {primary && (
            <button className="bar-button primary" data-destructive={primary.destructive || undefined} disabled={!primary.enabled} tabIndex={-1} onClick={() => send('palette.primary')}>
              {primary.title}
              <KeyCaps caps={primary.caps} />
            </button>
          )}
          {view.actions && (
            <button className="bar-button" tabIndex={-1} onClick={() => send('palette.actions')}>
              {t('Actions')}
              <KeyCaps caps={['Ctrl', 'K']} />
            </button>
          )}
        </div>
      )}
    </footer>
  );
}
