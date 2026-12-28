import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource-variable/inter/opsz.css';
import '../tokens.css';
import '../src/base.css';
import { connect } from '../src/bridge';
import { applyLook } from '../src/look';
import { Palette } from '../src/palette/Palette';
import { publishSprings } from '../src/spring';
import type { Look } from '../src/types';
import { demo } from './core';
import './demo.css';

// A page someone reads must not lose its place because the palette likes the keyboard. It takes it once it is clicked.
const focus = HTMLElement.prototype.focus;
let isAsked = window.parent === window;
HTMLElement.prototype.focus = function (options) {
  if (isAsked) focus.call(this, { ...options, preventScroll: true });
};
window.addEventListener('pointerdown', () => {
  isAsked = true;
  setTimeout(() => document.querySelector<HTMLInputElement>('.menu input, input.search')?.focus());
}, true);

// On a page Tab goes on to the next link, and a palette that keeps it would be a trap.
window.addEventListener('keydown', (e) => e.key === 'Tab' && e.stopImmediatePropagation(), true);

const dark = matchMedia('(prefers-color-scheme: dark)');
const still = matchMedia('(prefers-reduced-motion: reduce)');
const lookNow = (): Look => ({
  dark: dark.matches,
  translucent: true,
  highContrast: false,
  accent: null,
  animations: !still.matches,
  // On a phone the panel fills the frame and keeps its letters readable.
  scale: 1,
  language: 'en',
});

function Demo() {
  const [look, setLook] = useState(lookNow);
  useEffect(() => {
    const again = () => setLook(lookNow());
    for (const m of [dark, still]) m.addEventListener('change', again);
    return () => [dark, still].forEach((m) => m.removeEventListener('change', again));
  }, []);
  applyLook(look, true);
  return <Palette look={look} />;
}

publishSprings();
document.documentElement.dataset.host = 'browser';
document.documentElement.dataset.view = 'palette';
window.addEventListener('contextmenu', (e) => e.preventDefault());
void connect(demo).then(() => createRoot(document.getElementById('root')!).render(<StrictMode><Demo /></StrictMode>));
