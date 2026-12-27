import { useEffect, useRef, useState } from 'react';
import logo from '../../../brand/png/logo-512.png';
import glyph from '../../../brand/tray-dark.svg?raw';
import { send } from '../bridge';
import type { Look } from '../types';
import './intro.css';

// The original's own timing, in seconds, and its measures.
const DURATION = 3.16;
const REVEAL = 1.2;
const DIM = 1.3;
const GLOW = { delay: 0.14, duration: 1.32 };
const ZOOM = { delay: 0.99, duration: 1.41, reach: 4.4 };
const FADE = { start: 0.48, length: 0.44 };
const LIFT = 0.09;
const MARK = 96;
const LANDED = 84;
const FEATHER = 480;
const HANDED_OVER = 0.64;

const progress = (at: number, start: number, length: number) => Math.min(Math.max((at - start) / length, 0), 1);
const ease = (t: number) => t * t * t * (t * (6 * t - 15) + 10);
/** The curve's height where it has come this far across. */
function bezier(x1: number, y1: number, x2: number, y2: number) {
  const on = (a: number, b: number, t: number) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
  return (x: number) => {
    let [low, high] = [0, 1];
    for (let i = 0; i < 24; i++) {
      const middle = (low + high) / 2;
      if (on(x1, x2, middle) < x) low = middle;
      else high = middle;
    }
    return x <= 0 ? 0 : x >= 1 ? 1 : on(y1, y2, low);
  };
}
const glowCurve = bezier(0.16, 0, 0.35, 1);
const liftCurve = bezier(0.72, 0, 0.28, 1);
const revealCurve = bezier(0.43, 0, 0.27, 1);
const dimCurve = bezier(0.42, 0, 0.58, 1);

/** A little noise, so the glow shows no bands. */
function grain() {
  const side = 128;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = side;
  const context = canvas.getContext('2d')!;
  const image = context.createImageData(side, side);
  let seed = 0x71ac57;
  for (let i = 0; i < side * side; i++) {
    seed = (Math.imul(seed, 1_664_525) + 1_013_904_223) >>> 0;
    image.data.fill(seed >>> 24, i * 4, i * 4 + 3);
    image.data[i * 4 + 3] = 255;
  }
  context.putImageData(image, 0, 0);
  return `url(${canvas.toDataURL()})`;
}
/** The logo's jar, as the tray has it: drawn in the logo's own measure around its middle. */
const SHAPE = new DOMParser().parseFromString(glyph, 'image/svg+xml').querySelector('g')!.innerHTML;
const HALF = 512;

const query = new URLSearchParams(location.search);
const given = (name: string) => Number(query.get(name));

/** The first run: the display goes dark, and the logo comes out of the glow and lands on the guide. */
export function Intro(_: { look: Look }) {
  const root = useRef<HTMLDivElement>(null);
  const [noise] = useState(grain);
  useEffect(() => {
    const part = (name: string) => root.current!.querySelector<HTMLElement>(`[data-part=${name}]`)!;
    const [around, inside, glow, mark] = ['around', 'inside', 'glow', 'mark'].map(part) as [HTMLElement, HTMLElement, HTMLElement, HTMLElement];
    const hole = root.current!.querySelector('#jar')!;
    const guide = { x: given('left'), y: given('top'), width: given('width'), height: given('height') };
    const landing = { x: given('x'), y: given('y') };
    const { innerWidth: width, innerHeight: height } = window;
    const diagonal = Math.hypot(width, height);
    glow.style.setProperty('--radius', `${diagonal * 0.57}px`);
    Object.assign(inside.style, { left: `${guide.x}px`, top: `${guide.y}px`, width: `${guide.width}px`, height: `${guide.height}px` });
    // Everything but the guide, which opens for itself.
    const [r, b] = [guide.x + guide.width, guide.y + guide.height];
    around.style.clipPath = `path(evenodd, "M0 0H${width}V${height}H0Z M${guide.x} ${guide.y}H${r}V${b}H${guide.x}Z")`;
    const farthest = Math.hypot(Math.max(landing.x - guide.x, r - landing.x), Math.max(landing.y - guide.y, b - landing.y));
    const radius = farthest + FEATHER;
    const stops = Array.from({ length: 13 }, (_, i) => i / 12);

    const start = performance.now();
    let frame = 0;
    let told = false;
    const draw = (now: number) => {
      const at = (now - start) / 1000;
      const phase = progress(at, 0, DIM);
      const dim = (1 - (1 - phase) ** 5 * (1 + 5 * phase)) * 0.94;
      const zoom = ease(progress(at, ZOOM.delay, ZOOM.duration));
      const shown = ease(progress(zoom, FADE.start, FADE.length));
      const lifts = ZOOM.delay + ZOOM.duration + LIFT;
      const lift = liftCurve(progress(at, lifts, DURATION - lifts));
      const size = MARK + (LANDED - MARK) * lift;
      const scale = ((diagonal * ZOOM.reach) / MARK) ** (1 - zoom);
      glow.style.opacity = String(glowCurve(progress(at, GLOW.delay, GLOW.duration)) * (1 - shown));
      glow.style.clipPath = zoom > 0 ? 'url(#jar)' : '';
      hole.setAttribute('transform', `translate(${width / 2} ${height / 2}) scale(${(size * scale) / (2 * HALF)}) translate(${-HALF} ${-HALF})`);
      const x = width / 2 + (landing.x - width / 2) * lift;
      const y = height / 2 + (landing.y - height / 2) * lift;
      mark.style.opacity = at > DURATION + HANDED_OVER ? '0' : String(shown);
      mark.style.transform = `translate(${x - LANDED / 2}px, ${y - LANDED / 2}px) scale(${(size * scale) / LANDED})`;

      const opened = at - DURATION;
      around.style.opacity = String(dim * (1 - dimCurve(progress(opened, REVEAL / 2, REVEAL / 2))));
      inside.style.opacity = String(dim);
      if (opened >= 0) {
        if (!told) void send('onboarding.landed');
        told = true;
        const t = revealCurve(progress(opened, 0, REVEAL));
        const ring = stops.map((p) => `rgb(0 0 0 / ${p * p * (3 - 2 * p)}) ${(farthest + FEATHER * p) * t}px`);
        const mask = `radial-gradient(circle ${radius}px at ${landing.x - guide.x}px ${landing.y - guide.y}px, ${ring.join(', ')})`;
        inside.style.maskImage = t < 1 ? mask : 'linear-gradient(transparent, transparent)';
      }
      if (opened > REVEAL) void send('onboarding.introduced');
      else frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);
  return (
    <div className="intro" ref={root} aria-hidden>
      <svg width="0" height="0">
        <clipPath id="jar" clipPathUnits="userSpaceOnUse" dangerouslySetInnerHTML={{ __html: SHAPE }} />
      </svg>
      <div data-part="around" />
      <div data-part="inside" />
      <div data-part="glow">
        <i style={{ backgroundImage: noise }} />
      </div>
      <img data-part="mark" src={logo} alt="" width={LANDED} height={LANDED} />
    </div>
  );
}
