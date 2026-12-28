import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { IconView } from '../IconView';
import { ScrollArea } from '../ScrollArea';
import { Symbol } from '../Symbol';
import type { Option } from './types';

interface Props {
  anchor: RefObject<HTMLElement | null>;
  options: Option[];
  /** The value in force, which is ticked. Undefined when the menu adds something. */
  value?: Option['value'];
  /** With a field to narrow a long list. */
  prompt?: string;
  /** Stays open: each pick turns one on or off. */
  many?: boolean;
  onPick: (value: Option['value']) => void;
  onClose: () => void;
}
const EDGE = 8;

/** A menu beside its button: under it, or above it where there is no room. */
export function Popup({ anchor, options, value, prompt, many, onPick, onClose }: Props) {
  const [typed, setTyped] = useState('');
  const shown = useMemo(() => {
    const text = typed.trim().toLocaleLowerCase();
    return prompt && text ? options.filter((o) => o.title.toLocaleLowerCase().includes(text)) : options;
  }, [options, typed, prompt]);
  const [lit, setLit] = useState(() => Math.max(0, options.findIndex((o) => o.value === value)));
  const box = useRef<HTMLDivElement>(null);
  const quick = useRef({ text: '', at: 0 });
  const close = useRef(onClose);
  close.current = onClose;
  useLayoutEffect(() => {
    const el = box.current;
    const from = anchor.current?.getBoundingClientRect();
    if (!el || !from) return;
    const { width, height } = el.getBoundingClientRect();
    const below = from.bottom + 4;
    const top = below + height > innerHeight - EDGE && from.top - 4 - height > EDGE ? from.top - 4 - height : Math.min(below, innerHeight - EDGE - height);
    el.style.top = `${Math.max(EDGE, top)}px`;
    el.style.left = `${Math.min(Math.max(EDGE, value === undefined ? from.left : from.right - width), innerWidth - EDGE - width)}px`;
    if (!prompt) el.focus();
  }, []);
  useEffect(() => {
    const outside = (e: Event) => {
      const at = e.target as Node;
      if (!box.current?.contains(at) && !anchor.current?.contains(at)) close.current();
    };
    const gone = () => close.current();
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('blur', gone);
    window.addEventListener('resize', gone);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      if (!document.activeElement || document.activeElement === document.body) anchor.current?.focus();
      window.removeEventListener('blur', gone);
      window.removeEventListener('resize', gone);
    };
  }, []);
  useLayoutEffect(() => {
    // Newer engines answer with a promise, which an effect may not return.
    void box.current?.querySelector('[data-lit]')?.scrollIntoView({ block: 'nearest' });
  }, [lit, shown]);
  const keys = (e: React.KeyboardEvent) => {
    const last = shown.length - 1;
    const to = { ArrowDown: Math.min(lit + 1, last), ArrowUp: Math.max(lit - 1, 0), Home: 0, End: last }[e.key];
    e.stopPropagation();
    if (to !== undefined) setLit(to);
    else if (e.key === 'Escape' || e.key === 'Tab') onClose();
    else if (e.key === 'Enter' || (e.key === ' ' && !prompt)) shown[lit] && onPick(shown[lit].value);
    else if (!prompt && e.key.length === 1 && !e.ctrlKey && !e.altKey) {
      const now = performance.now();
      const text = (now - quick.current.at < 800 ? quick.current.text : '') + e.key.toLocaleLowerCase();
      quick.current = { text, at: now };
      const at = shown.findIndex((o) => o.title.toLocaleLowerCase().startsWith(text));
      if (at >= 0) setLit(at);
    } else return;
    e.preventDefault();
  };
  return createPortal(
    <div ref={box} className="settings-popup" role="listbox" tabIndex={-1} data-search={prompt ? true : undefined} onKeyDown={keys}>
      {prompt && (
        <label className="settings-search">
          <Symbol name="magnifyingglass" size={13} />
          <input
            autoFocus
            value={typed}
            placeholder={prompt}
            aria-label={prompt}
            spellCheck={false}
            onChange={(e) => {
              setTyped(e.target.value);
              setLit(0);
            }}
          />
        </label>
      )}
      <ScrollArea className="settings-options">
        {shown.map((o, i) => (
          <div key={String(o.value)}>
            {o.section && o.section !== shown[i - 1]?.section && <h3>{o.section}</h3>}
            <div className="settings-option" role="option" data-rule={o.rule} data-danger={o.danger} aria-selected={many ? o.on === true : o.value === value} data-lit={i === lit || undefined} onPointerMove={() => setLit(i)} onClick={() => onPick(o.value)}>
              {(many || value !== undefined) && <span className="settings-tick">{(many ? o.on : o.value === value) && <Symbol name="checkmark" size={13} weight={2.6} />}</span>}
              {o.icon && (
                <span className="settings-icon">
                  <IconView icon={o.icon} points={20} />
                </span>
              )}
              <span>{o.title}</span>
            </div>
          </div>
        ))}
      </ScrollArea>
    </div>,
    document.body,
  );
}

/** Anything else that opens beside its button. */
export function Bubble({ anchor, onClose, children }: { anchor: RefObject<HTMLElement | null>; onClose: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const at = anchor.current!.getBoundingClientRect();
    el.style.top = `${Math.min(at.bottom + 6, innerHeight - 8 - el.offsetHeight)}px`;
    el.style.left = `${Math.min(at.right - el.offsetWidth, innerWidth - 8 - el.offsetWidth)}px`;
    el.querySelector('button')?.focus();
    const outside = (e: Event) => {
      const to = e.target as Node;
      if (!el.contains(to) && !anchor.current?.contains(to)) onClose();
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('blur', onClose);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('blur', onClose);
    };
  }, []);
  return createPortal(
    <div
      ref={box}
      className="settings-popup editor-bubble"
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === 'Escape') onClose();
      }}
    >
      {children}
    </div>,
    document.body,
  );
}
