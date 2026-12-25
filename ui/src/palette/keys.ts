import type { PaletteView } from '../types';
import { send } from '../bridge';
import { disarmHover } from '../hover';

const EDITING = new Set(['a', 'c', 'v', 'x', 'z']);
const CARET = new Set(['ArrowLeft', 'ArrowRight', 'Backspace', 'Delete', 'Home', 'End']);
const MODIFIERS = new Set(['Control', 'Alt', 'Shift', 'Meta']);

/** Whether the text field keeps this key for itself. */
function belongsToField(e: KeyboardEvent, view: PaletteView): boolean {
  if (e.isComposing || e.getModifierState('AltGraph')) return true;
  // A form's fields are fields like any other: it only leaves, saves and opens Settings by key.
  if (view.hidesField && !view.menu) return !(e.key === 'Escape' || (e.ctrlKey && (e.key === 'Enter' || e.key === ',')));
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
      if (view.menu) return !(view.menu.depth > 0 || view.menu.items[view.menu.selection]?.submenu);
      if (view.presentation === 'compactBar') return view.query !== '' || view.bar.length === 0;
      return view.body?.kind !== 'grid';
  }
  if (e.ctrlKey && !e.altKey) return CARET.has(e.key) || (!e.shiftKey && EDITING.has(e.key.toLowerCase()));
  return !e.ctrlKey && !e.altKey;
}

/** Sends the palette's keys to the core, and shows the favorites' digits once Ctrl is held on its own. */
export function installKeys(current: () => PaletteView | null) {
  const root = document.documentElement;
  let timer = 0;
  let chorded = false;
  const release = () => {
    clearTimeout(timer);
    chorded = false;
    root.removeAttribute('data-slots');
  };
  const down = (e: KeyboardEvent) => {
    disarmHover();
    if (e.key === 'Control' && !e.repeat && !chorded) {
      timer = window.setTimeout(() => root.setAttribute('data-slots', ''), 400);
    } else if (e.ctrlKey && e.key !== 'Control') {
      clearTimeout(timer);
      chorded = true;
      root.removeAttribute('data-slots');
    }
    const view = current();
    if (!view || MODIFIERS.has(e.key) || belongsToField(e, view)) return;
    e.preventDefault();
    // A held key repeats for moving, never for acting.
    if (e.repeat && !e.key.startsWith('Arrow')) return;
    void send('palette.key', { key: e.key, ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, repeat: e.repeat });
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
