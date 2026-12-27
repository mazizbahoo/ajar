import { useLayoutEffect, useRef, useState } from 'react';
import { t } from '../t';
import { send } from '../bridge';
import { IconView } from '../IconView';
import { Symbol } from '../Symbol';
import type { Strip } from '../types';

/** The highlighted row's fields, in the header. */
export function Arguments({ strip, focused, token }: { strip: Strip; focused: string | null; token: string }) {
  const box = useRef<HTMLDivElement>(null);
  // Only a field the caret has been in and left may say it still wants a value.
  const [visited, setVisited] = useState<ReadonlySet<string>>(new Set());
  useLayoutEffect(() => {
    if (!focused) return;
    const el = [...box.current!.querySelectorAll<HTMLElement>('[data-argument]')].find((e) => e.dataset.argument === focused);
    el?.focus();
  }, [focused, token]);

  return (
    <div ref={box} className="strip">
      {strip.icon && (
        <span className="row-icon">
          <IconView icon={strip.icon} />
        </span>
      )}
      {strip.fields.map((f) => {
        const owed = visited.has(f.id) && !f.optional && !f.value;
        const common = {
          'data-argument': f.id,
          'data-owed': owed || undefined,
          'data-empty': !f.value || undefined,
          className: 'argument',
          style: { '--letters': [...f.title].length } as React.CSSProperties,
          title: owed ? t('%@ — required', f.title) : f.optional ? t('%@ — optional', f.title) : f.title,
          'aria-label': f.title,
          onFocus: () => void (strip.focus !== f.id && send('palette.argument', { field: f.id })),
          onBlur: () => setVisited((v) => new Set(v).add(f.id)),
        };
        return f.choice ? (
          <button key={f.id} {...common} tabIndex={-1} aria-haspopup="menu" onClick={() => send('palette.argument', { field: f.id, options: true })}>
            <span>{f.value || f.title}</span>
            <Symbol name="chevron.down" weight={3} />
          </button>
        ) : (
          <input
            key={f.id}
            {...common}
            tabIndex={-1}
            type={f.secret ? 'password' : 'text'}
            defaultValue={f.value}
            placeholder={f.title}
            spellCheck={false}
            autoComplete="off"
            onInput={(e) => send('palette.argument', { field: f.id, value: e.currentTarget.value })}
          />
        );
      })}
    </div>
  );
}
