import { useEffect, useRef, useState, type ReactNode } from 'react';
import { send } from '../bridge';
import { IconView } from '../IconView';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { Icon } from '../types';
import { Bubble, Popup } from './Popup';
import type { Group, Option } from './types';
import '../dialog/dialog.css';
import './editor.css';

/** Mirrors `crates/app/src/settings/editor.rs`. */
interface Choice {
  value: string;
  title: string;
}
interface Base {
  id: number;
  title: string;
  name: string;
  positions: Choice[];
  canSave: boolean;
  error: string | null;
  words: Record<'cancel' | 'save' | 'name' | 'size' | 'offset' | 'position' | 'width' | 'height' | 'w' | 'h' | 'x' | 'y', string>;
}
interface Side {
  text: string;
  unit: string;
}
interface Size extends Base {
  kind: 'size';
  subtitle: string;
  prompt: string;
  width: Side;
  height: Side;
  x: string;
  y: string;
  position: string;
  units: Choice[];
  unit: string;
  unitHeight: string;
}
interface Entry {
  id: string;
  name: string;
  icon: Icon;
  front: boolean;
  position: string;
  argument: string | null;
  shown: { symbol: string; text: string } | null;
  width: string;
  height: string;
  x: string;
  y: string;
}
interface Canvas {
  ratio: number;
  label: string;
  windows: { id: string; icon: Icon; selected: boolean; x: number; y: number; w: number; h: number }[];
}
interface Layout extends Base {
  kind: 'layout';
  symbol: string;
  ownSymbol: string | null;
  symbols: string[];
  gap: boolean;
  tabs: { uuid: string; name: string }[];
  display: string | null;
  caption: string;
  canvas: Canvas | null;
  entries: Option[];
  entry: Entry | null;
  links: { title: string; link: string }[];
  more: Record<
    | 'prompt' | 'icon' | 'automatic' | 'gap' | 'gapDetail' | 'layout' | 'add' | 'search' | 'none' | 'editing' | 'remove' | 'argument'
    | 'noArgument' | 'file' | 'folder' | 'url' | 'links' | 'front' | 'frontDetail' | 'display' | 'away' | 'awayLabel',
    string
  >;
}
/** Lines like a page's own, about one thing. */
interface Panel {
  kind: 'panel';
  id: string;
  title: string;
  subtitle: string;
  icon?: Icon;
  symbol?: string;
  busy?: boolean;
  error: string | null;
  /** What it was changed to waits for Save. */
  saves: boolean;
  /** Not yet: something it needs is missing. */
  off?: boolean;
  /** A plain Enter does what the last button does. */
  enters?: boolean;
  /** A list at the side, and what is chosen there beside it. */
  wide?: boolean;
  uninstall?: string;
  /** Puts back what we wrote ourselves. */
  resets?: { title: string; off: boolean };
  words: { cancel: string; save: string };
  groups: Group[];
}
export type Editing = Size | Layout | Panel;

const edit = (what: string, value?: unknown, finished = false) => send('settings.edit', { what, value, finished });

/** A panel over the page with one thing to edit. The page behind it waits. */
export function Editor({ editing: e, aside, head, children }: { editing: Editing; aside?: ReactNode; head?: ReactNode; children?: ReactNode }) {
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const before = document.activeElement;
    panel.current?.querySelector<HTMLElement>(e.kind === 'panel' ? 'input, [aria-selected="true"]' : 'input')?.focus();
    return () => void (before instanceof HTMLElement && before.focus());
  }, []);
  const [saves, off] = e.kind === 'panel' ? [e.saves, e.off] : [true, false];
  // Heard wherever the focus is, also when what had it is gone.
  useEffect(() => {
    const keys = (k: KeyboardEvent) => {
      if (k.isComposing) return;
      const last = e.kind === 'panel' && !e.saves ? 'cancel' : 'save';
      if (k.key === 'Escape') leave();
      else if (k.key === 'Enter' && e.kind === 'panel' && e.enters && k.target instanceof HTMLInputElement) last === 'save' ? !e.off && void edit(last) : leave();
      // In a layout a plain Enter belongs to the field it is pressed in.
      else if (k.key === 'Enter' && (e.kind !== 'panel' || (e.saves && !e.off)) && (k.ctrlKey || (e.kind === 'size' && !(k.target instanceof HTMLButtonElement)))) void edit('save');
      else if (k.key === 'Tab') {
        const all = [...panel.current!.querySelectorAll<HTMLElement>('input, textarea, button:not(:disabled)')];
        const [from, to] = k.shiftKey ? [all[0], all[all.length - 1]] : [all[all.length - 1], all[0]];
        if (document.activeElement !== from && panel.current!.contains(document.activeElement)) return;
        to?.focus();
      } else return;
      k.preventDefault();
    };
    window.addEventListener('keydown', keys);
    return () => window.removeEventListener('keydown', keys);
  }, [e.kind, saves, off]);
  return (
    <div className="editor-veil">
      <div ref={panel} className="editor" data-kind={e.kind} data-wide={(e.kind === 'panel' && e.wide) || undefined} data-long={(e.kind === 'panel' && e.enters && !e.wide) || undefined} role="dialog" aria-modal="true" aria-label={e.title}>
        {e.kind === 'size' ? <SizeEditor e={e} /> : e.kind === 'layout' ? <LayoutEditor e={e} /> : <PanelEditor e={e} aside={aside} head={head}>{children}</PanelEditor>}
      </div>
    </div>
  );
}

/** What is only said when its field is left is said first. */
function leave() {
  if (document.activeElement instanceof HTMLInputElement) document.activeElement.blur();
  void edit('cancel');
}

function PanelEditor({ e, aside, head, children }: { e: Panel; aside?: ReactNode; head?: ReactNode; children: ReactNode }) {
  return (
    <>
      <header>
        {(e.icon || e.symbol) && <span className="editor-badge">{e.icon ? <IconView icon={e.icon} points={36} /> : <Symbol name={e.symbol!} size={24} />}</span>}
        <span className="editor-title">
          <h2>{e.title}</h2>
          {e.subtitle && <p>{e.subtitle}</p>}
        </span>
        {e.busy && <Symbol name="progress.indicator" size={16} />}
      </header>
      {aside ? (
        <div className="editor-split">
          <div className="editor-aside">{aside}</div>
          <div className="editor-detail">
            {head}
            <ScrollArea className="editor-lines">
              <div className="settings-form">{children}</div>
            </ScrollArea>
          </div>
        </div>
      ) : (
        <ScrollArea className="editor-lines">
          <div className="settings-form">{children}</div>
        </ScrollArea>
      )}
      {e.error && (
        <p className="editor-error" role="alert">
          {e.error}
        </p>
      )}
      <footer>
        {e.uninstall && (
          <button className="modal-button" data-role="destructive" onClick={() => edit('uninstall')}>
            {e.uninstall}
          </button>
        )}
        {e.resets && (
          <button className="modal-button" disabled={e.resets.off} onClick={() => edit('reset')}>
            {e.resets.title}
          </button>
        )}
        <span className="spacer" />
        <button className="modal-button" data-role={e.saves || !e.wide ? 'cancel' : 'primary'} onClick={leave}>
          {e.words.cancel}
        </button>
        {e.saves && (
          <button className="modal-button" data-role="primary" disabled={e.off} onClick={() => edit('save')}>
            {e.words.save}
          </button>
        )}
      </footer>
    </>
  );
}

function Name({ value, prompt, label }: { value: string; prompt: string; label: string }) {
  const [text, setText] = useState(value);
  return (
    <input
      value={text}
      placeholder={prompt}
      aria-label={label}
      spellCheck={false}
      onChange={(k) => {
        setText(k.target.value);
        void edit('name', k.target.value);
      }}
    />
  );
}

/** Says each keystroke, so what is saved is what is seen; held to its range when it is left. */
function NumberField({ what, label, name, suffix, value }: { what: string; label: string; name: string; suffix: string; value: string }) {
  const [text, setText] = useState(value);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (document.activeElement !== field.current) setText(value);
  }, [value]);
  const finish = () => void edit(what, text, true).then((now) => typeof now === 'string' && setText(now));
  return (
    <label className="editor-field" title={name}>
      <span>{label}</span>
      <input
        ref={field}
        value={text}
        aria-label={name}
        inputMode="decimal"
        spellCheck={false}
        onChange={(k) => {
          setText(k.target.value);
          void edit(what, k.target.value);
        }}
        onBlur={finish}
        onKeyDown={(k) => {
          if (k.key === 'Enter' && !k.ctrlKey) finish();
          else if (k.key === 'Escape' && text !== value) {
            setText(value);
            k.stopPropagation();
          }
        }}
      />
      <i />
      <span>{suffix}</span>
    </label>
  );
}

function Positions({ value, all, label }: { value: string; all: Choice[]; label: string }) {
  return (
    <div className="editor-positions" role="radiogroup" aria-label={label}>
      {all.map((p) => (
        <button key={p.value} role="radio" aria-checked={p.value === value} aria-label={p.title} title={p.title} data-at={p.value} onClick={() => edit('position', p.value)}>
          <i />
        </button>
      ))}
    </div>
  );
}

const Field = ({ title, children }: { title: string; children: ReactNode }) => (
  <div className="editor-group">
    <h3>{title}</h3>
    {children}
  </div>
);

function SizeEditor({ e }: { e: Size }) {
  const w = e.words;
  const side = (what: 'width' | 'height', label: string) => (
    <div className="editor-side">
      <NumberField key={e[what].unit} what={what} label={label} name={w[what]} suffix={e.units.find((u) => u.value === e[what].unit)!.title} value={e[what].text} />
      <span className="editor-units" role="radiogroup" aria-label={what === 'width' ? e.unit : e.unitHeight}>
        {e.units.map((u) => (
          <button key={u.value} role="radio" aria-checked={u.value === e[what].unit} onClick={() => edit(`${what}Unit`, u.value)}>
            {u.title}
          </button>
        ))}
      </span>
    </div>
  );
  return (
    <>
      <header>
        <h2>{e.title}</h2>
        <p>{e.subtitle}</p>
      </header>
      <Field title={w.name}>
        <span className="editor-text">
          <Name value={e.name} prompt={e.prompt} label={w.name} />
        </span>
      </Field>
      <Field title={w.size}>
        <div className="editor-pair">
          {side('width', w.w)}
          {side('height', w.h)}
        </div>
      </Field>
      <Field title={w.offset}>
        <div className="editor-pair">
          <NumberField what="x" label="X" name={w.x} suffix="pt" value={e.x} />
          <NumberField what="y" label="Y" name={w.y} suffix="pt" value={e.y} />
        </div>
      </Field>
      <Field title={w.position}>
        <Positions value={e.position} all={e.positions} label={w.position} />
      </Field>
      {e.error && <p className="editor-error">{e.error}</p>}
      <footer>
        <button className="modal-button" data-role="cancel" onClick={() => edit('cancel')}>
          {w.cancel}
        </button>
        <button className="modal-button" data-role="primary" disabled={!e.canSave} onClick={() => edit('save')}>
          {w.save}
        </button>
      </footer>
    </>
  );
}

function LayoutEditor({ e }: { e: Layout }) {
  const { words: w, more: m, entry } = e;
  return (
    <>
      <div className="editor-columns">
        <section className="editor-preview">
          <h2>{e.title}</h2>
          <Preview canvas={e.canvas} away={m.away} awayLabel={m.awayLabel} />
          <div className="editor-caption">
            <span>{e.caption}</span>
            <span role="tablist" aria-label={m.display}>
              {e.tabs.map((t, i) => (
                <button key={t.uuid} role="tab" aria-selected={t.uuid === e.display} aria-label={`${m.display} ${i + 1}, ${t.name}`} title={t.name} onClick={() => edit('display', t.uuid)}>
                  {i + 1}
                </button>
              ))}
            </span>
          </div>
        </section>
        <ScrollArea className="editor-inspector">
          <div className="editor-inspector-body">
            <Field title={w.name}>
              <span className="editor-field">
                <Name value={e.name} prompt={m.prompt} label={w.name} />
                <i />
                <IconPicker e={e} />
              </span>
            </Field>
            <Switch title={m.gap} detail={m.gapDetail} on={e.gap} onFlip={(on) => edit('gap', on)} />
            <hr />
            <Field title={m.layout}>
              <Entries e={e} />
            </Field>
            {entry && (
              <>
                <Argument key={entry.id} e={e} entry={entry} />
                <Switch title={m.front} detail={m.frontDetail} on={entry.front} onFlip={(on) => edit('front', on)} />
                <hr />
                <Field title={w.size}>
                  <div className="editor-pair">
                    <NumberField key={`w${entry.id}`} what="width" label={w.w} name={w.width} suffix="%" value={entry.width} />
                    <NumberField key={`h${entry.id}`} what="height" label={w.h} name={w.height} suffix="%" value={entry.height} />
                  </div>
                </Field>
                <Field title={w.offset}>
                  <div className="editor-pair">
                    <NumberField key={`x${entry.id}`} what="x" label="X" name={w.x} suffix="pt" value={entry.x} />
                    <NumberField key={`y${entry.id}`} what="y" label="Y" name={w.y} suffix="pt" value={entry.y} />
                  </div>
                </Field>
                <Field title={w.position}>
                  <Positions value={entry.position} all={e.positions} label={w.position} />
                </Field>
              </>
            )}
          </div>
        </ScrollArea>
      </div>
      <footer>
        {e.error && <p className="editor-error">{e.error}</p>}
        <span className="spacer" />
        <button className="modal-button" data-role="cancel" onClick={() => edit('cancel')}>
          {w.cancel}
        </button>
        <button className="modal-button" data-role="primary" disabled={!e.canSave} onClick={() => edit('save')}>
          {w.save}
          <kbd>Ctrl</kbd>
          <kbd>↵</kbd>
        </button>
      </footer>
    </>
  );
}

/** The display at its own shape, as large as there is room for. */
function Preview({ canvas, away, awayLabel }: { canvas: Canvas | null; away: string; awayLabel: string }) {
  return (
    <div className="editor-canvas" role="img" aria-label={canvas?.label ?? awayLabel}>
      <div className="editor-ground" style={canvas ? ({ '--ratio': canvas.ratio } as React.CSSProperties) : { inset: 0 }} data-away={!canvas || undefined}>
        {canvas
          ? canvas.windows.map((v) => (
              <span
                key={v.id}
                data-selected={v.selected || undefined}
                style={{ left: `${v.x * 100}%`, top: `${v.y * 100}%`, width: `${v.w * 100}%`, height: `${v.h * 100}%` }}
              >
                <i>
                  <IconView icon={v.icon} points={22} />
                </i>
              </span>
            ))
          : away}
      </div>
    </div>
  );
}

function Switch({ title, detail, on, onFlip }: { title: string; detail: string; on: boolean; onFlip: (on: boolean) => void }) {
  return (
    <div className="editor-switch">
      <span onClick={() => onFlip(!on)}>
        <strong>{title}</strong>
        <small>{detail}</small>
      </span>
      <button className="settings-switch" data-small role="switch" aria-checked={on} aria-label={title} onClick={() => onFlip(!on)}>
        <i />
      </button>
    </div>
  );
}

function Entries({ e }: { e: Layout }) {
  const m = e.more;
  const [apps, setApps] = useState<Option[] | null>(null);
  const [open, setOpen] = useState(false);
  const [plus, list] = [useRef<HTMLButtonElement>(null), useRef<HTMLButtonElement>(null)];
  const options: Option[] = e.entry ? [...e.entries, { value: null, title: m.remove, rule: true, danger: true }] : e.entries;
  return (
    <div className="editor-entries">
      <button
        ref={plus}
        className="editor-field"
        aria-label={m.add}
        title={m.add}
        disabled={!e.display}
        onClick={() => (apps ? setApps(null) : void send('settings.apps').then((all) => setApps(all as Option[])))}
      >
        <Symbol name="plus" size={12} weight={2.6} />
      </button>
      {apps && (
        <Popup
          anchor={plus}
          options={apps}
          prompt={m.search}
          onClose={() => setApps(null)}
          onPick={(app) => {
            setApps(null);
            void edit('add', app);
          }}
        />
      )}
      <button ref={list} className="editor-field" aria-label={m.editing} aria-haspopup="listbox" aria-expanded={open} disabled={!e.entries.length} onClick={() => setOpen(!open)}>
        {e.entry && (
          <span className="settings-icon">
            <IconView icon={e.entry.icon} points={20} />
          </span>
        )}
        <span data-faint={!e.entry || undefined}>{e.entry?.name ?? m.none}</span>
        <Symbol name="chevron.down" size={11} />
      </button>
      {open && (
        <Popup
          anchor={list}
          options={options}
          value={e.entry?.id ?? ''}
          onClose={() => setOpen(false)}
          onPick={(id) => {
            setOpen(false);
            void (id === null ? edit('remove') : edit('entry', id));
          }}
        />
      )}
    </div>
  );
}

function Argument({ e, entry }: { e: Layout; entry: Entry }) {
  const m = e.more;
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState<string | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const fixed = ['none', 'file', 'folder', 'url'] as const;
  const options: Option[] = [
    ...fixed.map((value) => ({ value, title: value === 'none' ? m.noArgument : m[value] })),
    ...e.links.map((l, i) => ({ value: i, title: l.title, section: m.links })),
  ];
  const pick = (value: Option['value']) => {
    setOpen(false);
    if (value === 'url') return setUrl(entry.argument ?? '');
    setUrl(null);
    if (value === 'none') void edit('argument', null);
    else if (typeof value === 'number') void edit('argument', e.links[value]!.link);
    else void edit(String(value));
  };
  return (
    <Field title={m.argument}>
      <button ref={button} className="editor-field" aria-label={m.argument} aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen(!open)}>
        {entry.shown && <Symbol name={entry.shown.symbol} size={14} />}
        <span data-faint={!entry.shown || undefined} title={entry.shown?.text}>
          {entry.shown?.text ?? m.noArgument}
        </span>
        <Symbol name="chevron.down" size={11} />
      </button>
      {open && <Popup anchor={button} options={options} onClose={() => setOpen(false)} onPick={pick} />}
      {url !== null && (
        <span className="editor-field">
          <input
            autoFocus
            value={url}
            placeholder="https://example.com"
            aria-label={m.url}
            spellCheck={false}
            onChange={(k) => {
              setUrl(k.target.value);
              void edit('argument', k.target.value);
            }}
          />
        </span>
      )}
    </Field>
  );
}

function IconPicker({ e }: { e: Layout }) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const pick = (symbol: string | null) => {
    setOpen(false);
    button.current?.focus();
    void edit('symbol', symbol);
  };
  return (
    <>
      <button ref={button} className="editor-icon" aria-label={e.more.icon} title={e.more.icon} aria-expanded={open} onClick={() => setOpen(!open)}>
        <Symbol name={e.symbol} size={14} />
        <Symbol name="chevron.down" size={11} />
      </button>
      {open && (
        <Bubble anchor={button} onClose={() => setOpen(false)}>
          <button className="editor-automatic" onClick={() => pick(null)}>
            <Symbol name="rectangle.3.group" size={15} />
            {e.more.automatic}
          </button>
          <hr />
          <div className="editor-symbols">
            {e.symbols.map((s) => (
              <button key={s} aria-label={s} aria-pressed={s === e.ownSymbol} onClick={() => pick(s)}>
                <Symbol name={s} size={16} />
              </button>
            ))}
          </div>
        </Bubble>
      )}
    </>
  );
}
