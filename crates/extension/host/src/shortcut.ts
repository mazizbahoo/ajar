// Shortcuts are written for the Mac, some with a variant for Windows. The app gets them as this PC's keyboard has them.
export interface Keys {
  modifiers: string[];
  key: string;
}
const NAMES: Record<string, string> = {
  arrowUp: 'up',
  arrowDown: 'down',
  arrowLeft: 'left',
  arrowRight: 'right',
  return: 'enter',
  backspace: 'backspace',
  delete: 'backspace',
  deleteForward: 'delete',
  pageUp: 'pageup',
  pageDown: 'pagedown',
};
/** The palette's own, and what a text field needs. */
const reserved = (k: Keys) => {
  if (!k.modifiers.length) return true;
  const plain = k.modifiers.length === 1 && k.modifiers[0] === 'ctrl';
  if (plain && 'kpachmqvwxz,.'.includes(k.key) && k.key.length === 1) return true;
  return k.modifiers.join() === 'alt' && k.key === 'f4';
};
export function keysOf(shortcut: any): Keys | undefined {
  if (!shortcut || typeof shortcut !== 'object') return undefined;
  const own = shortcut.Windows ?? shortcut.windows;
  const from = own ?? shortcut.macOS ?? shortcut;
  if (typeof from.key !== 'string' || !from.key) return undefined;
  const asked: string[] = from.modifiers ?? [];
  const all = new Set<string>();
  for (const m of asked) {
    if (m === 'shift') all.add('shift');
    else if (m === 'opt' || m === 'alt') all.add('alt');
    else if (m === 'windows') all.add('win');
    // Cmd becomes Ctrl, so a Mac's Ctrl needs another place.
    else if (m === 'ctrl' && !own) all.add('ctrl').add('alt');
    else if (m === 'ctrl' || m === 'cmd') all.add('ctrl');
  }
  const keys = {
    modifiers: ['win', 'ctrl', 'alt', 'shift'].filter((m) => all.has(m)),
    key: NAMES[from.key] ?? from.key.toLowerCase(),
  };
  return reserved(keys) ? undefined : keys;
}
const on = (key: string, ...modifiers: string[]) => ({ modifiers, key });
export const Common = {
  Copy: on('c', 'cmd', 'shift'),
  CopyDeeplink: on('c', 'cmd', 'shift'),
  CopyName: on('.', 'cmd', 'shift'),
  CopyPath: on(',', 'cmd', 'shift'),
  Save: on('s', 'cmd'),
  Duplicate: on('d', 'cmd'),
  Edit: on('e', 'cmd'),
  MoveDown: on('arrowDown', 'cmd', 'shift'),
  MoveUp: on('arrowUp', 'cmd', 'shift'),
  New: on('n', 'cmd'),
  Open: on('o', 'cmd'),
  OpenWith: on('o', 'cmd', 'shift'),
  Pin: on('p', 'cmd', 'shift'),
  Refresh: on('r', 'cmd'),
  Remove: on('x', 'ctrl'),
  RemoveAll: on('x', 'ctrl', 'shift'),
  ToggleQuickLook: on('y', 'cmd'),
};
