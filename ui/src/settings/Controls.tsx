import { createContext, useContext, useEffect, useMemo, useRef, useState } from 'react';
import { send } from '../bridge';
import { IconView } from '../IconView';
import { byName } from '../languages';
import { t } from '../t';
import { Middle } from '../Middle';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import { symbols } from '../symbols.gen';
import { Bubble, Popup } from './Popup';
import { RecorderField } from './Recorder';
import type { Control, Line, Option, Recording, Way } from './types';

const Context = createContext<{ words: Way['words']; recording: Recording | null }>(null!);
export const Words = Context.Provider;
export const useWords = () => useContext(Context);

export const act = (control: Control, value?: unknown) => void send(`${document.documentElement.dataset.view}.act`, { id: control.id, value });
type Of<K extends Control['k']> = Extract<Control, { k: K }>;
type Choices = Extract<Control, { options: Option[]; k: 'segments' | 'modes' | 'columns' }>;

export function Controls({ line, only = line.controls }: { line: Line; only?: Control[] }) {
  if (!only.length) return null;
  return (
    <span className="settings-controls">
      {only.map((c) => (
        <One key={c.id} control={c} line={line} />
      ))}
    </span>
  );
}

export function One({ control: c, line }: { control: Control; line: Line }) {
  switch (c.k) {
    case 'toggle':
      return (
        <button className="settings-switch" role="switch" aria-checked={c.on} aria-label={c.label ?? line.title} title={c.hint} disabled={c.off} data-small={c.small} onClick={() => act(c, !c.on)}>
          <i />
        </button>
      );
    case 'check':
      return (
        <button className="settings-check" role="checkbox" aria-checked={c.on} aria-label={c.label} title={c.hint || c.label} disabled={c.off} onClick={() => act(c, !c.on)}>
          {c.on && <Symbol name="checkmark" size={11} weight={3.4} />}
        </button>
      );
    case 'pick':
      return <Pick control={c} label={line.title} />;
    case 'segments':
      return (
        <span className="settings-segments" role="radiogroup" aria-label={line.title || undefined} data-words={c.options.some((o) => o.text === o.title) || undefined}>
          {c.options.map((o) => (
            <button key={String(o.value)} role="radio" aria-checked={o.value === c.value} aria-label={o.title} title={o.title} style={{ fontSize: o.points }} onClick={() => act(c, o.value)}>
              {o.text}
            </button>
          ))}
        </span>
      );
    case 'modes':
      return <Modes control={c} />;
    case 'columns':
      return <Columns control={c} />;
    case 'button':
      return (
        <button className="settings-button" data-danger={c.danger} data-glyph={c.symbol ? true : undefined} disabled={c.off} title={c.label} aria-label={c.label} onClick={() => act(c)}>
          {c.symbol ? <Symbol name={c.symbol} size={14} /> : c.title}
        </button>
      );
    case 'glyph':
      return (
        <button className="settings-glyph" data-danger={c.danger} disabled={c.off} title={c.label} aria-label={c.label} onClick={() => act(c)}>
          <Symbol name={c.symbol} size={15} />
        </button>
      );
    case 'remove':
      return (
        <button className="settings-clear" title={c.label} aria-label={c.label} onClick={() => act(c)}>
          <Symbol name="xmark.circle.fill" size={15} />
        </button>
      );
    case 'link':
      return (
        <button className="settings-link" aria-label={line.title} onClick={() => act(c)}>
          {c.text}
          <Symbol name="arrow.up.right" size={12} />
        </button>
      );
    case 'text':
      return <span className="settings-text">{c.text}</span>;
    case 'mark':
      return (
        <span className="settings-mark" data-tone={c.tone} title={c.hint} role="img" aria-label={c.hint}>
          <Symbol name={c.symbol} size={14} />
        </span>
      );
    case 'status':
      return (
        <span className="settings-status" data-tone={c.tone}>
          <i />
          {c.text}
        </span>
      );
    case 'stepper':
      return (
        <span className="settings-stepper">
          <button aria-label="+" disabled={c.value >= c.max} onClick={() => act(c, Math.min(c.max, c.value + c.step))}>
            <Symbol name="chevron.up" size={11} weight={2.6} />
          </button>
          <button aria-label="−" disabled={c.value <= c.min} onClick={() => act(c, Math.max(c.min, c.value - c.step))}>
            <Symbol name="chevron.down" size={11} weight={2.6} />
          </button>
        </span>
      );
    case 'alias':
      return <Alias control={c} />;
    case 'draft':
      return <Draft control={c} />;
    case 'recorder':
      return <RecorderField control={c} />;
    case 'hint':
      return (
        <button className="settings-hint" onClick={() => act(c)}>
          {c.text}
        </button>
      );
    case 'field':
      return <Field control={c} />;
    case 'area':
      return <Area control={c} tall={line.tall} />;
    case 'code':
      return (
        <span className="settings-code">
          <Middle text={c.text} />
        </span>
      );
    case 'choose':
      return null;
    case 'models':
      return <Models control={c} />;
    case 'icon':
      return <IconChoice control={c} />;
    case 'tints':
      return (
        <span className="settings-tints" role="radiogroup">
          {c.options.map((o) => (
            <button key={String(o.value)} role="radio" aria-checked={o.value === c.value} aria-label={o.title} title={o.title} data-tint={o.value} onClick={() => act(c, o.value)} />
          ))}
        </span>
      );
    case 'symbols':
      return <Symbols control={c} />;
    case 'busy':
      return <Symbol name="progress.indicator" size={16} />;
    case 'tick':
      return (
        <button className="settings-tick" role="checkbox" aria-checked={c.on} disabled={c.off} onClick={() => act(c, !c.on)}>
          <span className="settings-check" aria-hidden aria-checked={c.on}>
            {c.on && <Symbol name="checkmark" size={11} weight={3.4} />}
          </span>
          <span className="settings-icon">
            <IconView icon={c.icon} points={20} />
          </span>
          <span>{c.title}</span>
          {c.beside && <small>{c.beside}</small>}
        </button>
      );
    case 'go':
      return (
        <button className="settings-go" onClick={() => act(c)}>
          {c.text}
        </button>
      );
    case 'name':
      return <Name control={c} />;
    case 'secret':
      return <Secret control={c} />;
    case 'city':
      return null;
    case 'gap':
      return <span className="spacer" />;
  }
}

/** A button that opens a menu of values, or one that adds something from a menu. */
function Pick({ control: c, label }: { control: Of<'pick'>; label: string }) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  // The first stands for none of them.
  const options = useMemo(
    () => (c.languages ? [...c.options.slice(0, 1), ...byName(c.options.slice(1).map((o) => String(o.value))).map(([value, title]): Option => ({ value, title }))] : c.options),
    [c.options, c.languages],
  );
  const now = options.find((o) => o.value === c.value);
  const isGlyph = c.title === '';
  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  return (
    <>
      <button
        ref={button}
        className="settings-pick"
        data-plain={c.plain}
        data-adds={c.title !== undefined || undefined}
        data-glyph={isGlyph || undefined}
        title={c.label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={c.label ?? (c.title ? undefined : label || now?.title)}
        disabled={c.off}
        onClick={() => setOpen(!open)}
        onKeyDown={(e) => {
          if (!open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
            e.preventDefault();
            setOpen(true);
          }
        }}
      >
        {c.symbol && <Symbol name={c.symbol} size={14} />}
        {!c.title && c.plain && now?.icon && (
          <span className="settings-icon">
            <IconView icon={now.icon} points={20} />
          </span>
        )}
        {!isGlyph && <span>{c.title ?? now?.title}</span>}
        {c.title === undefined && <Symbol name="chevron.up.chevron.down" size={12} />}
      </button>
      {open && (
        <Popup
          anchor={button}
          options={options}
          value={c.title === undefined ? c.value : undefined}
          prompt={c.prompt}
          many={c.many}
          onClose={close}
          onPick={(value) => {
            if (!c.many) close();
            act(c, value);
          }}
        />
      )}
    </>
  );
}

function Alias({ control: c }: { control: Of<'alias'> }) {
  const { words } = useWords();
  const [text, setText] = useState(c.value);
  const reverting = useRef(false);
  useEffect(() => setText(c.value), [c.value]);
  const commit = () => {
    if (reverting.current) reverting.current = false;
    else if (text !== c.value) act(c, text);
  };
  return (
    <span className="settings-alias" data-off={c.off} inert={c.off}>
      <input
        value={text}
        placeholder={words.alias}
        aria-label={c.label}
        spellCheck={false}
        disabled={c.off}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur();
          if (e.key === 'Escape') {
            reverting.current = true;
            setText(c.value);
            e.currentTarget.blur();
          }
          if (e.key === 'Tab') {
            // Down the column of aliases, and not across the line.
            const all = [...document.querySelectorAll<HTMLInputElement>('.settings-alias input:enabled')];
            const next = all[all.indexOf(e.currentTarget) + (e.shiftKey ? -1 : 1)];
            if (next) {
              e.preventDefault();
              next.focus();
              next.select();
            }
          }
        }}
      />
      {text && (
        <button
          tabIndex={-1}
          aria-label={words.clearAlias}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            setText('');
            act(c, '');
          }}
        >
          <Symbol name="xmark.circle.fill" size={12} />
        </button>
      )}
    </span>
  );
}

function Draft({ control: c }: { control: Of<'draft'> }) {
  const [text, setText] = useState('');
  const add = () => {
    if (!text.trim()) return;
    act(c, text);
    setText('');
  };
  return (
    <>
      <input className="settings-field" value={text} placeholder={c.prompt} aria-label={c.label} spellCheck={false} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && add()} />
      <button className="settings-button" disabled={!text.trim()} onClick={add}>
        {c.title}
      </button>
    </>
  );
}

/** A name that is changed where it stands. */
function Name({ control: c }: { control: Of<'name'> }) {
  const [text, setText] = useState(c.value);
  const reverting = useRef(false);
  useEffect(() => setText(c.value), [c.value]);
  const commit = () => {
    if (!reverting.current && text !== c.value) act(c, text);
    reverting.current = false;
  };
  return (
    <input
      className="settings-rename"
      value={text}
      placeholder={c.prompt}
      aria-label={c.label}
      spellCheck={false}
      onChange={(e) => setText(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          reverting.current = true;
          setText(c.value);
        }
        if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
      }}
    />
  );
}

export function Secret({ control: c }: { control: Of<'secret'> }) {
  const [text, setText] = useState('');
  const [shown, setShown] = useState(false);
  // Forgotten on the other side once it was used.
  useEffect(() => {
    if (!c.set) setText('');
  }, [c.set]);
  const word = shown ? c.hide : c.show;
  return (
    <span className="settings-secret">
      <input
        className="settings-field"
        type={shown ? 'text' : 'password'}
        value={text}
        placeholder={c.prompt}
        aria-label={c.label}
        autoComplete="off"
        spellCheck={false}
        onChange={(e) => {
          setText(e.target.value);
          act(c, e.target.value);
        }}
        onKeyDown={(e) => e.key === 'Enter' && act(c)}
      />
      <button aria-label={word} title={word} aria-pressed={shown} onClick={() => setShown(!shown)}>
        <Symbol name={shown ? 'eye.slash' : 'eye'} size={14} />
      </button>
    </span>
  );
}

/** Our own small pictures of the two ways the launcher opens. */
function Modes({ control: c }: { control: Choices }) {
  return (
    <span className="settings-modes" role="radiogroup">
      {c.options.map((o) => (
        <button key={String(o.value)} role="radio" aria-checked={o.value === c.value} aria-label={o.title} onClick={() => act(c, o.value)}>
          <span className="settings-desk">
            <span className="settings-mini" data-compact={o.value === true || undefined}>
              <i />
              {o.value !== true && [0, 1, 2, 3].map((n) => <b key={n} />)}
            </span>
          </span>
          {o.title}
        </button>
      ))}
    </span>
  );
}

/** Dots along the lines of the grid the picker opens with, on one lattice so they meet where lines cross. */
function Columns({ control: c }: { control: Choices }) {
  return (
    <span className="settings-columns" role="radiogroup">
      {c.options.map((o: Option) => (
        <button key={String(o.value)} role="radio" aria-checked={o.value === c.value} aria-label={o.label} onClick={() => act(c, o.value)}>
          <svg viewBox="0 0 72 72">
            <path d={dots(Number(o.value))} />
          </svg>
          {o.title}
        </button>
      ))}
    </span>
  );
}
function dots(columns: number) {
  const count = columns * 4;
  const step = 72 / count;
  let path = '';
  for (let y = 0; y <= count; y++) {
    for (let x = 0; x <= count; x++) {
      const down = x % 4 === 0 && x > 0 && x < count;
      const across = y % 4 === 0 && y > 0 && y < count;
      if (down || across) path += `M${(x * step).toFixed(2)} ${(y * step).toFixed(2)}h0`;
    }
  }
  return path;
}

function Field({ control: c }: { control: Of<'field'> }) {
  const [text, setText] = useState(c.value);
  const own = useRef(c.value);
  // What was found or chosen elsewhere comes in; an older answer never undoes what is typed.
  useEffect(() => {
    if (c.value !== own.current && document.activeElement !== field.current) setText((own.current = c.value));
  }, [c.value]);
  const epoch = useRef(c.epoch);
  useEffect(() => {
    if (epoch.current === c.epoch) return;
    epoch.current = c.epoch;
    setText((own.current = ''));
  }, [c.epoch]);
  const field = useRef<HTMLInputElement>(null);
  const said = useRef(c.value);
  const leave = () => {
    if (!c.late || said.current === own.current) return;
    act(c, (said.current = own.current));
  };
  return (
    <input
      ref={field}
      className="settings-field"
      data-mono={c.mono}
      data-short={c.short}
      type={c.secret ? 'password' : 'text'}
      value={text}
      placeholder={c.prompt}
      aria-label={c.label}
      disabled={c.off}
      spellCheck={false}
      autoComplete="off"
      onChange={(e) => {
        setText((own.current = e.target.value));
        if (!c.late) act(c, e.target.value);
      }}
      onBlur={leave}
      onKeyDown={(e) => {
        if (e.key !== 'Enter' || e.ctrlKey || !(c.submits || c.late)) return;
        e.preventDefault();
        e.stopPropagation();
        if (c.submits) act(c, null);
        else leave();
      }}
    />
  );
}

/** Every symbol there is, by any words of its name. */
function Symbols({ control: c }: { control: Of<'symbols'> }) {
  const [text, setText] = useState('');
  const found = useMemo(() => {
    const words = text.toLowerCase().split(/[\s.]+/).filter(Boolean);
    return Object.keys(symbols).filter((s) => words.every((w) => s.includes(w)));
  }, [text]);
  return (
    <span className="settings-symbols">
      <label className="settings-search">
        <Symbol name="magnifyingglass" size={13} />
        <input value={text} placeholder={c.prompt} aria-label={c.prompt} spellCheck={false} onChange={(e) => setText(e.target.value)} />
      </label>
      {found.length ? (
        <ScrollArea>
          <div role="radiogroup">
            {found.map((s) => (
              <button key={s} role="radio" aria-checked={s === c.value} aria-label={s} title={s} onClick={() => act(c, s)}>
                <Symbol name={s} size={17} />
              </button>
            ))}
          </div>
        </ScrollArea>
      ) : (
        <p>{c.none}</p>
      )}
    </span>
  );
}

function Area({ control: c, tall }: { control: Of<'area'>; tall?: boolean }) {
  const [text, setText] = useState(c.value);
  const [shown, setShown] = useState(!c.hides || !c.value.trim());
  const own = useRef(c.value);
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (c.value !== own.current && document.activeElement !== field.current) setText((own.current = c.value));
  }, [c.value]);
  const word = shown ? t('Hide the prompt') : t('Show the prompt');
  return (
    <span className="settings-area" data-tall={tall}>
      {c.hides && (
        <span className="settings-area-head">
          <small>{text.trim() ? t('Added to every message') : t('Nothing added')}</small>
          <button title={word} aria-label={word} aria-pressed={shown} disabled={!text.trim()} onClick={() => setShown(!shown)}>
            <Symbol name={shown ? 'eye.slash' : 'eye'} size={14} />
          </button>
        </span>
      )}
      <textarea
        ref={field}
        value={text}
        placeholder={c.prompt}
        aria-label={c.label}
        data-hidden={!shown || undefined}
        readOnly={!shown}
        tabIndex={shown ? undefined : -1}
        spellCheck={false}
        onChange={(e) => {
          setText((own.current = e.target.value));
          act(c, e.target.value);
        }}
      />
    </span>
  );
}

function Models({ control: c }: { control: Of<'models'> }) {
  return (
    <ScrollArea className="settings-models">
      <div role="group" aria-label={c.label}>
        {c.options.map((o) => (
          <button key={String(o.value)} aria-label={o.label} onClick={() => act(c, o.value)}>
            <span>
              <span>{o.title}</span>
              {o.title !== o.value && <small>{o.value}</small>}
            </span>
            <Symbol name="plus.circle" size={16} />
          </button>
        ))}
      </div>
    </ScrollArea>
  );
}

function IconChoice({ control: c }: { control: Of<'icon'> }) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const pick = (value: Option['value']) => {
    setOpen(false);
    button.current?.focus();
    act(c, value);
  };
  return (
    <>
      <button ref={button} className="settings-pick" aria-label={c.label} title={c.label} aria-expanded={open} onClick={() => setOpen(!open)}>
        <Symbol name={c.value ?? c.fallback} size={14} />
        <span>{c.value ? c.custom : c.automatic}</span>
        <Symbol name="chevron.up.chevron.down" size={12} />
      </button>
      {open && (
        <Bubble anchor={button} onClose={() => setOpen(false)}>
          <button className="editor-automatic" onClick={() => pick(null)}>
            <Symbol name={c.fallback} size={15} />
            {c.automatic}
          </button>
          <hr />
          <div className="editor-symbols">
            {c.options.map((o) => (
              <button key={String(o.value)} aria-label={o.title} aria-pressed={o.value === c.value} onClick={() => pick(o.value)}>
                <Symbol name={String(o.value)} size={16} />
              </button>
            ))}
          </div>
        </Bubble>
      )}
    </>
  );
}
