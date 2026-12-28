import { useEffect, useLayoutEffect, useRef } from 'react';
import { send } from '../bridge';
import { IconView } from '../IconView';
import { Middle } from '../Middle';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { FormField, FormPage } from '../types';
import './form.css';

/** A copied text may span lines where the field holds one. */
function pasteLine(e: React.ClipboardEvent) {
  const text = e.clipboardData.getData('text/plain');
  if (!/[\r\n]/.test(text)) return;
  e.preventDefault();
  document.execCommand('insertText', false, text.trim().replace(/\s*[\r\n]+\s*/g, ' '));
}

/**
 * A screen of fields. They keep what is typed themselves and report it: the page comes again only when
 * something else about it changed.
 */
export function Form({ data, focus, scale }: { data: FormPage; focus: string | null; scale: number }) {
  const form = useRef<HTMLDivElement>(null);
  const last = useRef<HTMLElement | null>(null);
  const px = (n: number) => Math.round(n * scale);
  const field = (id: string) => form.current?.querySelector<HTMLElement>(`[data-field="${id}"]`);

  // Back where the caret was, after a menu or another window had the keys.
  useLayoutEffect(() => {
    if (focus !== null) (last.current ?? form.current?.querySelector<HTMLElement>('[data-field]'))?.focus();
  }, [focus]);

  const seen = useRef(data.insert?.n ?? 0);
  useEffect(() => {
    const { insert } = data;
    if (!insert || insert.n === seen.current) return;
    seen.current = insert.n;
    const el = field(insert.field) as HTMLTextAreaElement;
    el.focus();
    if (insert.whole) el.select();
    // Goes through the editor, so Ctrl Z takes it back.
    document.execCommand('insertText', false, insert.text);
  }, [data.insert?.n]);
  const sent = useRef(data.focus?.n ?? 0);
  useEffect(() => {
    if (!data.focus || data.focus.n === sent.current) return;
    sent.current = data.focus.n;
    field(data.focus.field)?.focus();
  }, [data.focus?.n]);

  // Tab walks the fields and comes round again.
  const walk = (e: React.KeyboardEvent) => {
    if (e.key !== 'Tab' || e.altKey) return;
    e.preventDefault();
    if (e.ctrlKey) {
      if (e.target instanceof HTMLTextAreaElement) document.execCommand('insertText', false, '\t');
      return;
    }
    const all = [...form.current!.querySelectorAll<HTMLElement>('[data-field]')];
    const at = all.indexOf(e.target as HTMLElement);
    all[(at + (e.shiftKey ? all.length - 1 : 1)) % all.length]?.focus();
  };
  return (
    <ScrollArea dissolve={{ top: px(78), bottom: px(80) }}>
      <div ref={form} className="form" data-layout={data.layout} inert={data.disabled} onKeyDown={walk} onFocus={(e) => (last.current = e.target.closest('[data-field]') ?? last.current)}>
        {data.columns.map((column, i) => (
          <div key={i} className="form-column">
            {column.map((f) => (
              <Field key={f.id} field={f} />
            ))}
            {i === data.columns.length - 1 && data.error && (
              <p className="form-error" role="alert">
                {data.error}
              </p>
            )}
          </div>
        ))}
      </div>
    </ScrollArea>
  );
}

/** Opens the menu `id`, keeping the caret where it is when it was clicked. */
const opens = (id: string) => ({
  'data-menu': id,
  onPointerDown: (e: React.PointerEvent) => e.preventDefault(),
  onClick: () => void send('palette.header', { id }),
});
const Chevron = () => <Symbol name="chevron.down" weight={2.6} />;

function Field({ field: f }: { field: FormField }) {
  const tell = (value: string | boolean) => void send('palette.form', { field: f.id, value });
  switch (f.kind) {
    case 'text':
      return (
        <div className="form-field" data-tall={f.note ? true : undefined}>
          <span className="form-title">{f.title}</span>
          <span className="form-box form-line">
            <input data-field={f.id} className="form-input" defaultValue={f.value} placeholder={f.placeholder} aria-label={f.label} aria-description={f.hint || undefined} spellCheck={false} autoComplete="off" onInput={(e) => tell(e.currentTarget.value)} />
            {f.icon && (
              <button className="form-icon" {...opens(f.icon.id)} data-field={f.icon.id} data-trailing data-open={f.icon.open || undefined} title={f.icon.help} aria-label={f.icon.label} aria-haspopup="menu">
                <Symbol name={f.icon.symbol} />
                <Chevron />
              </button>
            )}
            {f.button && (
              <button className="form-button" data-field={f.button.id} onClick={() => void send('palette.form', { field: f.button!.id, value: true })}>
                {f.button.title}
              </button>
            )}
          </span>
          {f.note && <p className="form-note">{f.note}</p>}
        </div>
      );
    case 'arguments': {
      const set = (field: string, value: string | boolean) => void send('palette.form', { field, value });
      return (
        <div className="form-field" data-tall data-inset={f.rows.length > 0 || undefined}>
          <span className="form-title">{f.title}</span>
          <div className="form-arguments">
            {f.rows.map((row, i) => (
              <div key={row.id} className="form-argument">
                <span>${i + 1}</span>
                <span className="form-box form-line">
                  <input data-field={row.id} className="form-input" defaultValue={row.value} placeholder={f.words.name} aria-label={`${f.words.name} $${i + 1}`} spellCheck={false} autoComplete="off" onInput={(e) => set(row.id, e.currentTarget.value)} />
                </span>
                <label className="form-check">
                  <input data-field={`${row.id}-optional`} type="checkbox" defaultChecked={row.optional} onChange={(e) => set(`${row.id}-optional`, e.target.checked)} />
                  <span>{f.words.optional}</span>
                </label>
                <button className="form-remove" data-field={`${row.id}-remove`} aria-label={f.words.remove} title={f.words.remove} onClick={() => set(`${row.id}-remove`, true)}>
                  <Symbol name="minus.circle" />
                </button>
              </div>
            ))}
            <button className="form-add" data-field={f.full ? undefined : 'add'} disabled={f.full} onClick={() => set('add', true)}>
              <Symbol name="plus" />
              {f.words.add}
            </button>
            <p className="form-note">{f.note}</p>
          </div>
        </div>
      );
    }
    case 'note':
      return (
        <div className="form-field" data-tall>
          <span className="form-title" />
          <p className="form-note">{f.text}</p>
        </div>
      );
    case 'choice':
      return (
        <div className="form-field">
          <span className="form-title">{f.title}</span>
          <button className="form-box form-choice" {...opens(f.id)} data-field={f.id} data-open={f.open || undefined} aria-label={`${f.title}: ${f.value}`} aria-haspopup="menu" onKeyDown={(e) => e.key === 'ArrowDown' && send('palette.header', { id: f.id })}>
            {f.icon && (
              <span className="form-choice-icon">
                <IconView icon={f.icon} points={20} />
              </span>
            )}
            <span className="form-choice-title">{f.value}</span>
            <Chevron />
          </button>
        </div>
      );
    case 'group':
      return (
        <div className="form-field">
          <span className="form-title">{f.title}</span>
          <div className="form-group">
            {f.fields.map((one) => (
              <Field key={one.id} field={one} />
            ))}
          </div>
        </div>
      );
    case 'check':
      return (
        <label className="form-check">
          <input data-field={f.id} type="checkbox" defaultChecked={f.value} onChange={(e) => tell(e.target.checked)} />
          <span>
            {f.title}
            <small>{f.hint}</small>
          </span>
        </label>
      );
    case 'area':
      return (
        <div className="form-field">
          <span className="form-title">{f.title}</span>
          <div className="form-box form-area" data-single={f.single || undefined} data-code={f.code || undefined}>
            <textarea data-field={f.id} defaultValue={f.value} aria-label={f.label} spellCheck={false} onKeyDown={f.single ? (e) => e.key === 'Enter' && e.preventDefault() : undefined} onPaste={f.single ? pasteLine : undefined} onInput={(e) => tell(e.currentTarget.value)} />
            {f.menu && (
              <button className="form-menu" {...opens(f.menu.id)} data-trailing={f.single || undefined} data-open={f.menuOpen || undefined} tabIndex={-1}>
                {f.menu.title}
                <Chevron />
              </button>
            )}
          </div>
          {f.preview !== undefined && (
            <p className="form-preview" data-warns={f.preview?.warns}>
              {f.preview?.symbol && <Symbol name={f.preview.symbol} />}
              {f.preview?.symbol ? <Middle text={f.preview.text} /> : f.preview?.text}
            </p>
          )}
          {f.note && <p className="form-note">{f.note}</p>}
        </div>
      );
  }
}
