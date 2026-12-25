import { useEffect, useLayoutEffect, useRef } from 'react';
import { send } from '../bridge';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { FormField, FormPage } from '../types';
import './form.css';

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
    // Goes through the editor, so Ctrl Z takes it back.
    document.execCommand('insertText', false, insert.text);
  }, [data.insert?.n]);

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
      <div ref={form} className="form" inert={data.disabled} onKeyDown={walk} onFocus={(e) => (last.current = e.target.closest('[data-field]') ?? last.current)}>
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

function Field({ field: f }: { field: FormField }) {
  const tell = (value: string | boolean) => void send('palette.form', { field: f.id, value });
  switch (f.kind) {
    case 'text':
      return (
        <label className="form-field">
          <span className="form-title">{f.title}</span>
          <input data-field={f.id} className="form-box form-input" defaultValue={f.value} placeholder={f.placeholder} aria-label={f.label} aria-description={f.hint} spellCheck={false} autoComplete="off" onInput={(e) => tell(e.currentTarget.value)} />
        </label>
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
          <div className="form-box form-area">
            <textarea data-field={f.id} defaultValue={f.value} aria-label={f.label} spellCheck={false} onInput={(e) => tell(e.currentTarget.value)} />
            {f.menu && (
              <button className="form-menu" data-menu={f.menu.id} data-open={f.menuOpen || undefined} tabIndex={-1} onPointerDown={(e) => e.preventDefault()} onClick={() => send('palette.header', { id: f.menu!.id })}>
                {f.menu.title}
                <Symbol name="chevron.down" weight={2.6} />
              </button>
            )}
          </div>
          {f.note && <p className="form-note">{f.note}</p>}
        </div>
      );
  }
}
