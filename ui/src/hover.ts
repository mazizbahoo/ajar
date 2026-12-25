import { send } from './bridge';

/**
 * Hover only lights a row once the pointer has moved on its own: a list that scrolls or appears under
 * a resting pointer chooses nothing. The movement is measured from where the list last moved.
 */
const SLOP = 3;
let anchor = { x: -1, y: -1 };
let last = { x: -1, y: -1 };
let armed = false;

function set(next: boolean) {
  if (armed === next) return;
  armed = next;
  document.documentElement.toggleAttribute('data-hover', armed);
}
export function disarmHover() {
  anchor = last;
  set(false);
}
export const isHoverArmed = () => armed;

window.addEventListener('pointermove', (e) => {
  last = { x: e.screenX, y: e.screenY };
  if (anchor.x < 0) anchor = last;
  if (!armed && Math.hypot(last.x - anchor.x, last.y - anchor.y) > SLOP) set(true);
});
window.addEventListener('wheel', disarmHover, { passive: true });

/** Lights a menu row under a deliberate pointer. */
export const hoverMenu = (i: number, selected: boolean) => {
  if (armed && !selected) send('palette.menuHover', { i });
};
