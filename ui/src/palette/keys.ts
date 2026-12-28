import type { PaletteView } from '../types';
import { send } from '../bridge';
import { disarmHover } from '../hover';

const EDITING = new Set(['a', 'c', 'v', 'x', 'z']);
const CARET = new Set(['ArrowLeft', 'ArrowRight', 'Backspace', 'Delete', 'Home', 'End']);
const MODIFIERS = new Set(['Control', 'Alt', 'Shift', 'Meta']);

/** A layout without Latin letters, or an input method, still strikes the chord by the key's place. */
export function latin(e: KeyboardEvent): string {
  if (!e.ctrlKey || e.key === ' ' || (e.key.length === 1 ? e.key < '\x7f' : e.key !== 'Process')) return e.key;
  const place = /^(?:Key|Digit|Numpad)(.)$/.exec(e.code)?.[1]?.toLowerCase();
  return place ?? { Period: '.', Comma: ',', Equal: '=', Minus: '-' }[e.code] ?? e.key;
}
/** The original's ⌃N, ⌃P, ⌃F and ⌃B stand for the arrows. */
const ARROWS: Record<string, string> = { n: 'ArrowDown', p: 'ArrowUp', f: 'ArrowRight', b: 'ArrowLeft' };
function arrowFor(e: KeyboardEvent): KeyboardEvent | null {
  const key = e.ctrlKey && e.altKey && !e.shiftKey && !e.getModifierState('AltGraph') && ARROWS[latin(e).toLowerCase()];
  if (!key) return null;
  const arrow = new KeyboardEvent('keydown', { key, repeat: e.repeat, isComposing: e.isComposing });
  Object.defineProperty(arrow, 'target', { value: e.target });
  return arrow;
}
/** Moves the caret, where a chord in place of an arrow is left to the field. */
function moveCaret(target: EventTarget | null, key: string) {
  if (!(target instanceof HTMLInputElement)) return;
  const at = (key === 'ArrowRight' ? target.selectionEnd : target.selectionStart) ?? 0;
  const to = target.selectionStart !== target.selectionEnd ? at : Math.max(0, at + (key === 'ArrowRight' ? 1 : -1));
  target.setSelectionRange(to, to);
}

/** Whether the text field keeps this key for itself. */
function belongsToField(e: KeyboardEvent, view: PaletteView): boolean {
  if (e.isComposing || e.getModifierState('AltGraph')) return true;
  // A form's fields are fields like any other: it only leaves, saves and opens Settings by key.
  if (view.hidesField && !view.menu) return !(e.key === 'Escape' || (e.ctrlKey && (e.key === 'Enter' || latin(e) === ',')));
  const target = e.target as HTMLElement;
  const choice = view.strip && !view.menu && target instanceof HTMLButtonElement && target.dataset.argument;
  if (choice && e.key === ' ') return false;
  // With nothing left to delete it leads back a screen.
  if (e.key === 'Backspace' && !view.menu && !e.ctrlKey && !e.altKey && !e.shiftKey) {
    return !(target instanceof HTMLInputElement) || target.dataset.argument !== undefined || target.value !== '';
  }
  switch (e.key) {
    case 'ArrowUp':
    case 'ArrowDown':
    case 'Enter':
    case 'Escape':
    case 'Tab':
      return false;
    case 'ArrowLeft':
    case 'ArrowRight':
      if (e.ctrlKey || e.shiftKey || e.altKey) return !e.altKey;
      if (view.widget && !view.menu) return false;
      if (view.menu) return !(view.menu.depth > 0 || view.menu.items[view.menu.selection]?.submenu);
      if (view.presentation === 'compactBar') return view.query !== '' || view.bar.length === 0;
      return view.body?.kind !== 'grid';
  }
  if (e.ctrlKey && !e.altKey) return CARET.has(e.key) || (!e.shiftKey && EDITING.has(latin(e).toLowerCase()));
  return !e.ctrlKey && !e.altKey;
}

/** An arrow at the edge of a field steps to the next one, or back to the search field. */
function leavesField(e: KeyboardEvent, view: PaletteView): 'back' | 'on' | null {
  const on = e.key === 'ArrowRight';
  if (!view.strip || view.menu || !(on || e.key === 'ArrowLeft') || e.ctrlKey || e.altKey || e.shiftKey || e.isComposing) return null;
  const el = e.target as HTMLInputElement;
  // Nothing stands before the search field.
  if (!on && el.dataset.argument === undefined) return null;
  const typed = el instanceof HTMLInputElement;
  const atEdge = !typed || (el.selectionStart === el.selectionEnd && el.selectionStart === (on ? el.value.length : 0));
  return atEdge ? (on ? 'on' : 'back') : null;
}

/** Sends the palette's keys to the core, and shows the favorites' digits once Ctrl is held on its own. */
export function installKeys(current: () => PaletteView | null) {
  const root = document.documentElement;
  let timer = 0;
  let chorded = false;
  // Keys struck while Tab is on its way to another field. They are for that field, so they wait for it.
  let held: (() => void)[] | null = null;
  const follow = async (sent: Promise<unknown>) => {
    if (held) return;
    held = [];
    const from = document.activeElement;
    await sent;
    for (let i = 0; i < 10 && document.activeElement === from; i++) await new Promise((r) => setTimeout(r, 10));
    const all: (() => void)[] = held;
    held = null;
    all.forEach((strike) => strike());
  };
  const release = () => {
    clearTimeout(timer);
    chorded = false;
    root.removeAttribute('data-slots');
  };
  const down = (pressed: KeyboardEvent) => {
    disarmHover();
    const arrow = arrowFor(pressed);
    if (arrow) pressed.preventDefault();
    const e = arrow ?? pressed;
    if (e.key === 'Control' && !e.repeat && !chorded) {
      timer = window.setTimeout(() => root.setAttribute('data-slots', ''), 400);
    } else if (e.ctrlKey && e.key !== 'Control') {
      clearTimeout(timer);
      chorded = true;
      root.removeAttribute('data-slots');
    }
    const view = current();
    const step = view && leavesField(e, view);
    if (step) {
      pressed.preventDefault();
      void follow(send('palette.key', { key: 'Tab', ctrl: false, alt: false, shift: step === 'back', repeat: false }));
      return;
    }
    if (!view || MODIFIERS.has(e.key)) return;
    if (held && !e.isComposing && !e.ctrlKey && !e.altKey && e.key.length === 1) {
      pressed.preventDefault();
      held.push(() => document.execCommand('insertText', false, e.key));
      return;
    }
    // A press on a reply, to pick some of it, takes the keyboard off the field; typing brings it back.
    if (document.activeElement === document.body && !e.isComposing && !(e.ctrlKey && /^[ac]$/i.test(latin(e)))) document.querySelector<HTMLInputElement>('input.search')?.focus();
    if (belongsToField(e, view)) {
      if (arrow) moveCaret(e.target, e.key);
      return;
    }
    pressed.preventDefault();
    // A held key repeats for moving, never for acting.
    if (e.repeat && !e.key.startsWith('Arrow') && e.key !== 'Backspace') return;
    const strike = () => send('palette.key', { key: latin(e), ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, repeat: e.repeat });
    if (held) held.push(() => void strike());
    else if (e.key === 'Tab') void follow(strike());
    else void strike();
  };
  const up = (e: KeyboardEvent) => {
    if (e.key === 'Control') release();
    // A bare Alt would otherwise move focus to a window menu that does not exist.
    if (e.key === 'Alt') e.preventDefault();
  };
  window.addEventListener('keydown', down, true);
  window.addEventListener('keyup', up, true);
  window.addEventListener('blur', release);
  return () => {
    window.removeEventListener('keydown', down, true);
    window.removeEventListener('keyup', up, true);
    window.removeEventListener('blur', release);
  };
}
