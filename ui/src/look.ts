import type { Look } from './types';

/** Puts the theme, background, motion and size on the root, where every stylesheet reads them. */
export function applyLook(look: Look, scales: boolean) {
  const root = document.documentElement;
  root.dataset.theme = look.dark ? 'dark' : 'light';
  root.dataset.background = look.translucent ? 'translucent' : 'solid';
  root.toggleAttribute('data-contrast', look.highContrast);
  root.toggleAttribute('data-still', !look.animations);
  root.lang = look.language;
  // Only the palette, its menus and its dialogs grow with the interface size.
  if (look.accent) root.style.setProperty('--focus-edge', look.accent);
  else root.style.removeProperty('--focus-edge');
  root.style.setProperty('--scale', String(scales ? look.scale : 1));
}
