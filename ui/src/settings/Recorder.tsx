import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { send } from '../bridge';
import { Symbol } from '../Symbol';
import { useWords } from './Controls';
import { Popup } from './Popup';
import type { Control, Recording } from './types';

const SIDES: Record<string, string> = {
  ControlLeft: 'leftControl',
  ControlRight: 'rightControl',
  AltLeft: 'leftAlt',
  AltRight: 'rightAlt',
  ShiftLeft: 'leftShift',
  ShiftRight: 'rightShift',
  MetaLeft: 'leftWin',
  MetaRight: 'rightWin',
};
/** A remote desktop or a key remapper may press a modifier without saying where on the keyboard it is. */
const sideOf = (e: KeyboardEvent) =>
  SIDES[e.code || `${e.key === 'AltGraph' ? 'Alt' : e.key}${e.location === KeyboardEvent.DOM_KEY_LOCATION_RIGHT ? 'Right' : 'Left'}`];

/** Pressed by the app itself while a modifier is down, so that Start and the menus stay shut. */
const NOTHING = 0xe8;

/** Tells the core of every key, and nobody else unless `passes` lets it through. */
export function useKeys(active: boolean, to: string, passes?: (e: KeyboardEvent) => boolean) {
  useEffect(() => {
    if (!active) return;
    const held = new Set<string>();
    const tell = () => void send(`${to}.held`, { keys: [...held] });
    const down = (e: KeyboardEvent) => {
      if (passes?.(e)) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat || e.keyCode === NOTHING) return;
      const side = sideOf(e);
      if (side) {
        held.add(side);
        return tell();
      }
      void send(`${to}.key`, { key: e.keyCode, ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, win: e.metaKey });
    };
    const up = (e: KeyboardEvent) => {
      if (passes?.(e)) return;
      e.preventDefault();
      e.stopPropagation();
      const side = sideOf(e);
      if (side && held.delete(side)) tell();
    };
    window.addEventListener('keydown', down, true);
    window.addEventListener('keyup', up, true);
    return () => {
      window.removeEventListener('keydown', down, true);
      window.removeEventListener('keyup', up, true);
    };
  }, [active, to, passes]);
}
/** While a recorder listens, every key is its own; a click elsewhere ends it. */
export function useRecording(action: string | null) {
  useKeys(!!action, 'settings');
  useEffect(() => {
    if (!action) return;
    const outside = (e: PointerEvent) => {
      const field = (e.target as Element).closest<HTMLElement>('.settings-recorder');
      if (field?.dataset.action !== action) void send('settings.record', { action: null });
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  }, [action]);
}

const Caps = ({ caps, prefix }: { caps: string[]; prefix: string | null }) =>
  caps.map((cap, i) => (
    <kbd key={i}>
      {prefix && <small>{prefix}</small>}
      {cap}
    </kbd>
  ));

export function RecorderField({ control: c }: { control: Extract<Control, { k: 'recorder' }> }) {
  const { words, recording } = useWords();
  const active = recording?.action === c.action;
  const [menu, setMenu] = useState(false);
  const field = useRef<HTMLButtonElement>(null);
  const toggle = () => void send('settings.record', { action: active ? null : c.action });
  return (
    <span
      className="settings-recorder"
      data-action={c.action}
      data-active={active || undefined}
      data-off={c.off}
      inert={c.off}
      onContextMenu={() => c.link && setMenu(true)}
    >
      <button ref={field} className="settings-recorder-field" onClick={toggle} title={c.refused ? words.refused : undefined}>
        {c.caps ? (
          <>
            {c.refused && <Symbol name="exclamationmark.triangle.fill" size={12} />}
            <Caps caps={c.caps} prefix={c.prefix} />
          </>
        ) : (
          <span>{active ? words.waiting : words.record}</span>
        )}
      </button>
      {c.caps && (
        <button className="settings-recorder-clear" aria-label={words.clear} onClick={() => send('settings.clearHotkey', { action: c.action })}>
          <Symbol name="xmark.circle.fill" size={12} />
        </button>
      )}
      {menu && (
        <Popup
          anchor={field}
          options={[{ value: 'link', title: words.copyLink, icon: { t: 'plain', symbol: 'link' } }]}
          onClose={() => setMenu(false)}
          onPick={() => {
            setMenu(false);
            void send('settings.copyLink', { action: c.action });
          }}
        />
      )}
    </span>
  );
}

/** What is heard so far, on a callout that points at the field. */
export function Recorder({ recording: r }: { recording: Recording }) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const field = [...document.querySelectorAll<HTMLElement>('.settings-recorder')].find((f) => f.dataset.action === r.action);
    if (!field) return;
    const follow = () => {
      const at = field.getBoundingClientRect();
      const { offsetWidth: width, offsetHeight: height } = el;
      const above = at.top - height - 10 > 8;
      const middle = at.left + at.width / 2;
      const left = Math.min(Math.max(8, middle - width / 2), innerWidth - 8 - width);
      el.dataset.side = above ? 'above' : 'below';
      el.style.top = `${above ? at.top - height - 10 : at.bottom + 10}px`;
      el.style.left = `${left}px`;
      el.style.setProperty('--tail', `${middle - left}px`);
    };
    follow();
    window.addEventListener('scroll', follow, true);
    window.addEventListener('resize', follow);
    return () => {
      window.removeEventListener('scroll', follow, true);
      window.removeEventListener('resize', follow);
    };
  });
  return createPortal(
    <div ref={box} className="settings-callout" role="status" data-example={r.example || undefined} data-conflict={r.conflict || undefined}>
      <span>
        <Caps caps={r.caps} prefix={r.prefix} />
      </span>
      <p>{r.label}</p>
    </div>,
    document.body,
  );
}
