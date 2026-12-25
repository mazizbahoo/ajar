import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { bridge, send } from '../bridge';
import { IconView } from '../IconView';
import { KeyCaps } from '../KeyCaps';
import { Symbol } from '../Symbol';
import type { Body, Detail, Look, PaletteView } from '../types';
import { ClipPreview } from './ClipPreview';
import { Arguments } from './Arguments';
import { CompactBar } from './CompactBar';
import { installKeys } from './keys';
import { MenuLayer } from './PopoverMenu';
import { Form } from './Form';
import { Grid } from './Grid';
import { Results } from './Results';
import './palette.css';

export function Palette({ look }: { look: Look }) {
  const [view, setView] = useState<PaletteView | null>(null);
  const latest = useRef<PaletteView | null>(null);

  useEffect(() => {
    let body: Body | undefined;
    let detail: Detail | null = null;
    const stop = bridge.listen((event, payload) => {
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
    <main className="panel" data-presentation={view.presentation} data-visible={view.visible || undefined} data-mode={view.mode}>
      {view.presentation === 'compactBar' ? <CompactBar view={view} /> : <div className="panel-ground" />}
      {!compact && view.body?.kind === 'list' && (
        <div className="content" data-split={view.detail ? true : undefined}>
          <Results view={view} sections={view.body.sections} empty={view.body.empty} scale={look.scale} />
          {view.detail && <ClipPreview detail={view.detail} visible={view.visible} />}
        </div>
      )}
      {!compact && view.body?.kind === 'grid' && (
        <div className="content">
          <Grid view={view} body={view.body} scale={look.scale} />
        </div>
      )}
      {!compact && view.body?.kind === 'page' && (
        <div className="content">
          <Form key={view.body.data.id} data={view.body.data} focus={view.menu ? null : `${view.tokens.focus} ${view.visible}`} scale={look.scale} />
        </div>
      )}
      <Header view={view} compact={compact} />
      {!compact && <BottomBar view={view} />}
      <MenuLayer menu={view.menu} scale={look.scale} />
      <div className="dimming" data-on={view.dimmed || undefined} />
    </main>
    </>
  );
}

function Header({ view, compact }: { view: PaletteView; compact: boolean }) {
  const field = useRef<HTMLInputElement>(null);
  const typing = useRef(0);
  const { tokens } = view;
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

  const drag = view.draggable
    ? (e: React.PointerEvent) => {
        if (e.button === 0) bridge.startDrag?.();
      }
    : undefined;
  return (
    <header className="header" style={{ '--count': view.presentation === 'compactBar' ? view.bar.length : 0 } as React.CSSProperties}>
      {view.mode === 'launcher' ? (
        <span className="header-icon" onPointerDown={drag}>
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
        onInput={(e) => {
          typing.current++;
          void send('palette.query', { text: e.currentTarget.value }).then(() => typing.current--);
        }}
        onKeyDown={(e) => {
          // Cleared here as well as in the core, so the next letter never joins the old query.
          if (e.key === 'Escape' && !view.menu && !e.nativeEvent.isComposing) e.currentTarget.value = '';
        }}
      />
      {strip && !compact && <Arguments key={`${strip.entry} ${tokens.reset}`} strip={strip} focused={view.menu ? null : strip.focus} token={`${tokens.focus} ${view.visible}`} />}
      {view.quickAiHint && (
        <button className="bar-button quick-ai" tabIndex={-1} onClick={() => send('palette.tab')}>
          Quick AI
          <KeyCaps caps={['Tab']} />
        </button>
      )}
      {!compact &&
        view.header.map((b) => (
          <button key={b.id} className="bar-button header-menu" title={b.help} data-open={b.open || undefined} tabIndex={-1} onClick={() => send('palette.header', { id: b.id })}>
            <IconView icon={b.icon} points={14} />
            <span>{b.title}</span>
            <span className="chevron">
              <Symbol name="chevron.down" weight={2.6} />
            </span>
          </button>
        ))}
    </header>
  );
}

function BottomBar({ view }: { view: PaletteView }) {
  const { primary } = view;
  // Focus stays in the field: a pressed control never takes the keys with it.
  const hold = (e: React.PointerEvent) => e.preventDefault();
  return (
    <footer className="bottom-bar" data-covered={view.menu?.anchor} onPointerDown={hold}>
      <button className="menu-circle glass" aria-label="Menu" tabIndex={-1} onClick={() => send('palette.appMenu')}>
        <i />
        <i />
      </button>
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
              Actions
              <KeyCaps caps={['Ctrl', 'K']} />
            </button>
          )}
        </div>
      )}
    </footer>
  );
}
