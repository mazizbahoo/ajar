import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { t } from '../t';
import { bridge, send } from '../bridge';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import './dialog.css';

type Role = 'standard' | 'destructive' | 'cancel';
interface Field {
  name: string;
  value: string;
  options: string[];
}
type Accessory =
  | { kind: 'volume'; level: number; symbol: string; text: string }
  | { kind: 'choices'; names: string[]; defaultIndex: number | null; selection: number }
  | { kind: 'fields'; fields: Field[]; focus: number; named: boolean }
  | { kind: 'text'; text: string };
interface Question {
  id: number;
  title: string;
  message: string | null;
  symbol: string | null;
  tone: 'neutral' | 'success' | 'danger';
  actions: { title: string; role: Role }[];
  defaultIndex: number;
  cancelIndex: number;
  accessory: Accessory | null;
  wide: boolean;
}

/** One question. The core owns it; this draws it, reports its keys, and tells the window how big it is. */
export function Dialog() {
  const [question, setQuestion] = useState<Question | null>(null);
  useEffect(() => {
    const stop = bridge.listen((event, payload) => event === 'dialog' && setQuestion(payload as Question | null));
    void send('dialog.ready');
    return stop;
  }, []);
  useEffect(() => {
    if (!question) bridge.overlay?.({ width: 0, height: 0 });
  }, [question === null]);
  return question && <Panel key={question.id} q={question} />;
}

function Panel({ q }: { q: Question }) {
  const panel = useRef<HTMLDivElement>(null);
  const tell = (command: string, args: object = {}) => send(`dialog.${command}`, { id: q.id, ...args });
  const lines = q.accessory?.kind === 'text';

  useLayoutEffect(() => {
    const el = panel.current!;
    const report = () => bridge.overlay?.({ width: el.offsetWidth, height: el.offsetHeight, radius: parseFloat(getComputedStyle(el).borderRadius) });
    report();
    const observer = new ResizeObserver(report);
    observer.observe(el);
    // A field takes the first focus. Without one no button does, and Enter still means the default.
    (el.querySelector<HTMLElement>('input, textarea, [data-options]') ?? el).focus();
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const steps = q.accessory?.kind === 'volume' || q.accessory?.kind === 'choices';
    const down = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      const arrow = steps && ({ ArrowUp: true, ArrowRight: true, ArrowDown: false, ArrowLeft: false } as Record<string, boolean>)[e.key];
      if (e.key === 'Escape') void tell('cancel');
      // A button reached with Tab is what Enter means then, as everywhere in Windows.
      else if (e.key === 'Enter' && document.activeElement instanceof HTMLButtonElement) return;
      else if (e.key === 'Enter' && (!lines || e.ctrlKey)) void tell('confirm');
      else if (typeof arrow === 'boolean') void tell('step', { up: arrow });
      else return;
      e.preventDefault();
    };
    window.addEventListener('keydown', down, true);
    return () => window.removeEventListener('keydown', down, true);
  }, [q.accessory?.kind]);

  const buttons = q.actions.map((a, i) => ({ ...a, i }));
  // Cancel leads a pair; a longer choice keeps its order and stacks.
  if (buttons.length === 2) buttons.sort((a, b) => Number(b.role === 'cancel') - Number(a.role === 'cancel'));
  return (
    <main className="dialog" ref={panel} tabIndex={-1} role="alertdialog" aria-label={q.title} data-wide={q.wide || undefined}>
      <div className="dialog-body">
        {q.symbol && (
          <span className="dialog-symbol" data-tone={q.tone}>
            <Symbol name={q.symbol} />
          </span>
        )}
        <div className="dialog-words">
          <h1>{q.title}</h1>
          {q.message && <p>{q.message}</p>}
        </div>
        {q.accessory && <Control accessory={q.accessory} set={(args) => tell('set', args)} submit={() => tell('confirm')} />}
      </div>
      <Actions count={buttons.length}>
        {buttons.map((b) => (
          <button
            key={b.i}
            className="modal-button"
            data-role={b.i === q.defaultIndex && b.role === 'standard' ? 'primary' : b.role}
            data-default={b.i === q.defaultIndex || undefined}
            title={b.i === q.defaultIndex ? (lines ? 'Ctrl ↵' : '↵') : b.i === q.cancelIndex ? 'Esc' : undefined}
            onClick={() => tell('choose', { i: b.i })}
          >
            {b.title}
          </button>
        ))}
      </Actions>
    </main>
  );
}

/** Two buttons stand side by side while both labels fit on a line. */
function Actions({ count, children }: { count: number; children: React.ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [stacked, setStacked] = useState(count > 2);
  useLayoutEffect(() => {
    if (count === 2 && [...box.current!.children].some((b) => b.scrollWidth > b.clientWidth)) setStacked(true);
  }, []);
  return (
    <div className="dialog-actions" ref={box} data-stacked={stacked || undefined}>
      {children}
    </div>
  );
}

function Control({ accessory: a, set, submit }: { accessory: Accessory; set: (args: object) => void; submit: () => void }) {
  switch (a.kind) {
    case 'volume':
      return (
        <div className="volume">
          <Symbol name={a.symbol} />
          <input type="range" min={0} max={1} step={0.01} value={a.level} tabIndex={-1} style={{ '--level': a.level } as React.CSSProperties} onChange={(e) => set({ level: Number(e.target.value) })} />
          <span>{a.text}</span>
        </div>
      );
    case 'choices':
      return <Options names={a.names} chosen={a.selection} usual={a.defaultIndex} pick={(selection) => set({ selection })} submit={submit} />;
    case 'text':
      return <textarea className="dialog-text" defaultValue={a.text} spellCheck={false} onChange={(e) => set({ text: e.target.value })} />;
    case 'fields':
      return (
        <div className="dialog-fields">
          {a.fields.map((f, i) => (
            <FieldRow key={i} field={f} named={a.named} set={(value) => set({ field: i, value })} submit={submit} />
          ))}
        </div>
      );
  }
}

function FieldRow({ field, named, set, submit }: { field: Field; named: boolean; set: (value: string) => void; submit: () => void }) {
  const [value, setValue] = useState(field.value);
  const change = (next: string) => {
    setValue(next);
    set(next);
  };
  const at = Math.max(0, field.options.indexOf(value));
  return (
    <label>
      {named && <span>{field.name}</span>}
      {field.options.length ? (
        <Options
          names={field.options}
          chosen={at}
          usual={null}
          pick={(i) => change(field.options[i]!)}
          submit={submit}
          keys={(delta) => change(field.options[Math.min(Math.max(at + delta, 0), field.options.length - 1)]!)}
        />
      ) : (
        <input className="dialog-field" value={value} placeholder={field.name} spellCheck={false} onChange={(e) => change(e.target.value)} />
      )}
    </label>
  );
}

interface OptionsProps {
  names: string[];
  chosen: number;
  usual: number | null;
  pick: (i: number) => void;
  submit: () => void;
  /** Set when the list takes the focus itself, among other fields. */
  keys?: (delta: number) => void;
}
function Options({ names, chosen, usual, pick, submit, keys }: OptionsProps) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // Newer engines answer with a promise, which an effect may not return.
    void list.current?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' });
  }, [chosen]);
  const rows = Math.min(names.length, 9);
  return (
    <div
      className="dialog-options"
      ref={list}
      role="listbox"
      data-options
      data-own={keys ? true : undefined}
      tabIndex={keys ? 0 : -1}
      style={{ '--rows': rows } as React.CSSProperties}
      onKeyDown={(e) => {
        if (!keys || (e.key !== 'ArrowDown' && e.key !== 'ArrowUp')) return;
        e.preventDefault();
        keys(e.key === 'ArrowDown' ? 1 : -1);
      }}
    >
      <ScrollArea>
        {names.map((name, i) => (
          <div key={i} role="option" aria-selected={i === chosen} className="dialog-option" onClick={() => pick(i)} onDoubleClick={submit}>
            <span>{name}</span>
            {i === usual && <em>{t('Default')}</em>}
            {i === chosen && <Symbol name="checkmark" weight={2.6} />}
          </div>
        ))}
      </ScrollArea>
    </div>
  );
}
