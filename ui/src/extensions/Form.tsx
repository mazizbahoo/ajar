import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { send } from '../bridge';
import { Middle } from '../Middle';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { PaletteView } from '../types';
import { openLink, type Words } from './Extension';
import { Picture } from './Picture';
import type { Drawn, Field, Input, Option } from './types';
import '../palette/form.css';

let changes = 0;
/** Tells the command what a field holds now. The number comes back with whatever it makes of it. */
function change(node: number, value: unknown): number {
  void send('palette.form', { field: 'change', value: { node, value, seq: ++changes } });
  return changes;
}
const heard = (field: 'focus' | 'blur' | 'menu', node: number) => void send('palette.form', { field, value: { node } });

/**
 * What a field shows: what was typed last, until the command has heard of all of it. An answer to an older keystroke
 * must never undo a newer one.
 */
function useValue<T>(f: { key: number; value: T; seq: number; reset?: number }): [T, (value: T) => void] {
  const [own, setOwn] = useState<{ value: T; seq: number; reset?: number } | null>(null);
  const holds = own && own.reset === f.reset && f.seq < own.seq;
  return [holds ? own.value : f.value, (value) => setOwn({ value, seq: change(f.key, value), reset: f.reset })];
}

export function Form({ view, data, scale }: { view: PaletteView; data: Drawn; scale: number }) {
  const form = useRef<HTMLDivElement>(null);
  const last = useRef<HTMLElement | null>(null);
  const px = (n: number) => Math.round(n * scale);
  const fields = data.fields ?? [];
  const at = (node?: number) => form.current?.querySelector<HTMLElement>(node === undefined ? '[data-field]' : `[data-field="${node}"]`);

  // Where it says, or else the first one; and back where it was, after a menu or another window had the keys.
  const first = fields.find((f): f is Input => 'autoFocus' in f && !!f.autoFocus);
  const focus = view.menu ? null : `${view.tokens.focus} ${view.visible}`;
  useLayoutEffect(() => {
    if (focus === null) return;
    const kept = last.current?.isConnected ? last.current : null;
    (kept ?? at(first?.key) ?? at())?.focus();
  }, [focus, fields.length > 0]);
  const asked = useRef(data.focus?.[1] ?? 0);
  useEffect(() => {
    const [node, n] = data.focus ?? [null, 0];
    if (n === asked.current || node === null) return;
    asked.current = n;
    at(node)?.focus();
  }, [data.focus?.[1]]);

  const walk = (e: React.KeyboardEvent) => {
    if (e.key !== 'Tab' || e.altKey || e.ctrlKey) return;
    // Not within a date, whose parts are walked first.
    const all = [...form.current!.querySelectorAll<HTMLElement>('[data-field]')];
    const from = all.indexOf((e.target as Element).closest<HTMLElement>('[data-field]')!);
    if (from < 0 || (e.target as HTMLInputElement).type?.startsWith('date')) return;
    e.preventDefault();
    all[(from + (e.shiftKey ? all.length - 1 : 1)) % all.length]?.focus();
  };
  return (
    <ScrollArea dissolve={{ top: px(78), bottom: px(80) }}>
      <div ref={form} className="form extension-form" onKeyDown={walk} onFocus={(e) => (last.current = (e.target as Element).closest<HTMLElement>('[data-field]') ?? last.current)}>
        <div className="form-column">
          {fields.map((f, i) => (
            <Row key={'key' in f ? f.key : `p${i}`} field={f} words={data.words} hasMenu={focus === null} />
          ))}
          {data.link && (
            <button className="extension-link" title={data.link.target} tabIndex={-1} onClick={() => openLink(data.link!.target)}>
              {data.link.text}
              <Symbol name="arrow.up.right" />
            </button>
          )}
        </div>
      </div>
    </ScrollArea>
  );
}

function Row({ field: f, words, hasMenu }: { field: Field; words: Words; hasMenu: boolean }) {
  if (f.kind === 'separator') return <hr className="extension-rule" />;
  if (f.kind === 'description') {
    return (
      <div className="form-field">
        {f.title && <span className="form-title">{f.title}</span>}
        <p className="extension-said">{f.text}</p>
      </div>
    );
  }
  return (
    <div className="form-field" onBlur={() => heard('blur', f.key)} onFocus={() => heard('focus', f.key)}>
      {f.title && <span className="form-title">{f.title}</span>}
      {f.kind === 'text' || f.kind === 'password' || f.kind === 'area' ? (
        <Text f={f} />
      ) : f.kind === 'checkbox' ? (
        <Check f={f} />
      ) : f.kind === 'date' ? (
        <DateField f={f} words={words} />
      ) : f.kind === 'files' ? (
        <Files f={f} words={words} />
      ) : (
        <Choice f={f} words={words} isLit={hasMenu} />
      )}
      {f.error && (
        <p className="form-note extension-error" role="alert">
          {f.error}
        </p>
      )}
      {f.info && <p className="form-note">{f.info}</p>}
    </div>
  );
}

type Of<K> = Extract<Input, { kind: K }>;
function Text({ f }: { f: Of<'text' | 'password' | 'area'> }) {
  const [value, set] = useValue<string>(f);
  const common = {
    'data-field': f.key,
    value: value ?? '',
    placeholder: f.placeholder,
    'aria-label': f.title || f.placeholder,
    'aria-invalid': !!f.error,
    spellCheck: false,
    onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => set(e.target.value),
  };
  return f.kind === 'area' ? (
    <div className="form-box form-area" data-single>
      <textarea {...common} rows={3} />
    </div>
  ) : (
    <span className="form-box form-line">
      <input {...common} className="form-input" type={f.kind === 'password' ? 'password' : 'text'} autoComplete="off" />
    </span>
  );
}

function Check({ f }: { f: Of<'checkbox'> }) {
  const [value, set] = useValue<boolean>(f);
  return (
    <label className="form-check">
      <input type="checkbox" data-field={f.key} checked={!!value} aria-label={f.label || f.title} onChange={(e) => set(e.target.checked)} />
      {f.label && <span>{f.label}</span>}
    </label>
  );
}

/** The parts of a date as its field writes them, in this PC's time. */
function written(at: number | null, time: boolean): string {
  if (at === null) return '';
  const d = new Date(at);
  const two = (n: number) => String(n).padStart(2, '0');
  const day = `${String(d.getFullYear()).padStart(4, '0')}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
  return time ? `${day}T${two(d.getHours())}:${two(d.getMinutes())}` : day;
}
function DateField({ f, words }: { f: Of<'date'>; words: Words }) {
  const [value, set] = useValue<number | null>(f);
  const [text, setText] = useState(written(value, f.time));
  const now = written(value, f.time);
  // Half a date is none yet, and stays in the field meanwhile.
  useEffect(() => setText(now), [now]);
  const type = (next: string) => {
    setText(next);
    const [day, clock] = next.split('T');
    const [y, m, d] = (day ?? '').split('-').map(Number);
    const [h = 0, min = 0] = (clock ?? '').split(':').map(Number);
    const at = next && y! >= 1000 ? new Date(y!, m! - 1, d!, h, min).getTime() : null;
    if (at !== value) set(at);
  };
  return (
    <span className="form-box form-line extension-date">
      <input
        className="form-input"
        data-field={f.key}
        type={f.time ? 'datetime-local' : 'date'}
        value={text}
        min={f.min === undefined ? undefined : written(f.min, f.time)}
        max={f.max === undefined ? undefined : written(f.max, f.time)}
        aria-label={f.title}
        onChange={(e) => type(e.target.value)}
      />
      {value !== null && <Clear label={words.clear} onClick={() => set(null)} />}
    </span>
  );
}
function Clear({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button className="extension-clear" title={label} aria-label={label} tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={onClick}>
      <Symbol name="xmark.circle.fill" />
    </button>
  );
}

function Choice({ f, words, isLit }: { f: Of<'dropdown' | 'tags'>; words: Words; isLit: boolean }) {
  const all = f.options.flatMap((s) => s.items);
  const chosen = f.kind === 'tags' ? f.value.map((v) => all.find((o) => o.value === v)).filter((o): o is Option => !!o) : all.filter((o) => o.value === f.value).slice(0, 1);
  const [asked, setAsked] = useState(false);
  useEffect(() => {
    if (!isLit) setAsked(false);
  }, [isLit]);
  const open = () => {
    if (!all.length) return;
    setAsked(true);
    heard('menu', f.key);
  };
  return (
    <button
      type="button"
      className="form-box form-line extension-choice"
      data-field={f.key}
      // Only the one whose menu it is: the menu opens under it.
      data-menu={asked ? 'ext-field' : undefined}
      data-open={(isLit && asked) || undefined}
      aria-label={[f.title, chosen.map((o) => o.title).join(', ')].filter(Boolean).join(', ')}
      aria-haspopup="menu"
      onClick={open}
      onKeyDown={(e) => {
        if (e.key === 'ArrowDown') open();
      }}
    >
      {chosen.length === 0 && <span data-empty>{f.placeholder || words.choose}</span>}
      {chosen.map((o) => (
        <span key={o.value} className={f.kind === 'tags' ? 'extension-tag' : 'extension-chosen'}>
          {o.icon && (
            <span className="extension-glyph">
              <Picture picture={o.icon} points={14} />
            </span>
          )}
          <span>{o.title}</span>
        </span>
      ))}
      <span className="spacer" />
      <Symbol name="chevron.down" weight={2.6} />
    </button>
  );
}

function Files({ f, words }: { f: Of<'files'>; words: Words }) {
  const choose = (folder: boolean) => void send('palette.form', { field: 'choose', value: { node: f.key, folder } });
  const drop = (path: string) => change(f.key, f.value.filter((p) => p !== path));
  const name = (path: string) => path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || path;
  // Windows chooses files or folders in a window each, so a field that takes both has two buttons.
  const kinds = [...(f.files || !f.folders ? [false] : []), ...(f.folders ? [true] : [])];
  return (
    <div className="extension-files">
      {f.value.map((path) => (
        <span key={path} className="form-box form-line" title={path}>
          <span className="extension-chosen">
            <span className="extension-glyph">
              <Picture picture={{ of: path }} points={16} />
            </span>
            <Middle text={name(path)} keep={10} />
          </span>
          <span className="spacer" />
          <Clear label={`${words.remove} ${name(path)}`} onClick={() => drop(path)} />
        </span>
      ))}
      {(f.several || !f.value.length) && (
        <span className="extension-pair">
          {kinds.map((folder, i) => (
            <button key={String(folder)} type="button" className="form-box form-line extension-choice" {...(i === 0 && { 'data-field': f.key })} onClick={() => choose(folder)} onKeyDown={(e) => e.key === 'Backspace' && f.value.length && drop(f.value.at(-1)!)}>
              <span data-empty>{folder ? words.chooseFolder : words.chooseFile}</span>
              <span className="spacer" />
              <Symbol name={folder ? 'folder' : 'doc'} />
            </button>
          ))}
        </span>
      )}
    </div>
  );
}
