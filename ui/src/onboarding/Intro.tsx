import { useEffect, useRef, useState } from 'react';
import logo from '../../../brand/png/logo-512.png';
import { send } from '../bridge';
import type { Look } from '../types';
import './intro.css';

/** When each part begins and how long it takes, in seconds. */
const TIMES = {
  dark: [0, 0.45],
  glow: [0.05, 0.9],
  rise: [0.15, 0.6],
  open: [0.8, 0.5],
  light: [0.82, 0.8],
  land: [1.4, 0.65],
  reveal: [2.05, 0.4],
} as const;
type Part = keyof typeof TIMES;
const OUT = 'cubic-bezier(0.16, 1, 0.3, 1)';
const BOTH = 'cubic-bezier(0.65, 0, 0.35, 1)';
/** The logo's side in the middle of the display, and in the guide. */
const LARGE = 460;
const LANDED = 84;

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
const query = new URLSearchParams(location.search);
const given = (name: string) => Number(query.get(name));

/** The first run: the display goes dark, the jar comes up closed, opens with its light, and lands on the guide as the logo.
 *  Only transforms and opacity move, all handed over at once, so the compositor draws it without waiting for this page. */
export function Intro(_: { look: Look }) {
  const root = useRef<HTMLDivElement>(null);
  const [noise] = useState(grain);
  useEffect(() => {
    let gone = false;
    let all: Animation[] = [];
    const part = (name: string) => root.current!.querySelector<HTMLElement>(`[data-part=${name}]`)!;
    const play = (name: string, times: Part, easing: string, frames: Keyframe[]) => {
      const [delay, duration] = TIMES[times];
      const animation = part(name).animate(frames, { delay: delay * 1000, duration: duration * 1000, easing, fill: 'both' });
      all.push(animation);
      return animation;
    };
    const start = () => {
      if (gone) return;
      const { innerWidth: width, innerHeight: height } = window;
      const middle = `translate(${width / 2 - LARGE / 2}px, ${height / 2 - LARGE / 2}px)`;
      const landing = `translate(${given('x') - LARGE / 2}px, ${given('y') - LARGE / 2}px) scale(${LANDED / LARGE})`;
      play('dark', 'dark', 'ease-out', [{ opacity: 0 }, { opacity: 1 }]);
      play('glow', 'glow', OUT, [{ opacity: 0, transform: 'scale(0.35)' }, { opacity: 1, transform: 'none' }]);
      play('jar', 'rise', OUT, [{ opacity: 0, transform: 'translateY(22%) scale(0.72)' }, { opacity: 1, transform: 'none' }]);
      play('lid', 'open', 'ease-out', [
        { transform: 'translateY(3.5%) rotate(0deg)', easing: OUT },
        { transform: 'translateY(-2.6%) rotate(-19deg)', offset: 0.5, easing: 'ease-in-out' },
        { transform: 'translateY(0) rotate(-13deg)' },
      ]);
      play('light', 'light', 'linear', [
        { opacity: 0, transform: 'scale(0.2)', easing: OUT },
        { opacity: 1, transform: 'scale(0.9)', offset: 0.45, easing: 'ease-in-out' },
        { opacity: 0, transform: 'scale(1.15)' },
      ]);
      play('logo', 'land', 'ease-out', [{ opacity: 0 }, { opacity: 1, offset: 0.6 }, { opacity: 1 }]);
      const land = play('mark', 'land', BOTH, [{ transform: middle }, { transform: landing }]);
      // On top of the glow's own entrance, and last, so it has the word once it begins.
      const [delay, duration] = TIMES.land;
      all.push(part('glow').animate([{ opacity: 1 }, { opacity: 0 }], { delay: delay * 1000, duration: duration * 1000, easing: BOTH, fill: 'forwards' }));
      const [later, length] = TIMES.reveal;
      const reveal = part('dark').animate([{ opacity: 1 }, { opacity: 0 }], { delay: later * 1000, duration: length * 1000, easing: BOTH, fill: 'forwards' });
      all.push(reveal);
      // The guide comes up beneath while all is still dark, and has the same logo in the same place.
      land.finished.then(() => send('onboarding.landed')).catch(() => {});
      reveal.finished.then(() => send('onboarding.introduced')).catch(() => {});
    };
    // Nothing moves before the logo is there to be drawn. Without it the guide must still come.
    void root.current!.querySelector('img')!.decode().catch(() => {}).then(start);
    return () => {
      gone = true;
      all.forEach((a) => a.cancel());
      all = [];
    };
  }, []);
  return (
    <div className="intro" ref={root} aria-hidden>
      <div data-part="dark" />
      <div data-part="glow">
        <i style={{ backgroundImage: noise }} />
      </div>
      <div data-part="mark" style={{ width: LARGE, height: LARGE }}>
        <div data-part="light" />
        <div data-part="jar">
          <svg viewBox="0 0 1024 1024">
            <defs>
              <linearGradient id="jar" gradientUnits="userSpaceOnUse" x1="470" y1="210" x2="540" y2="820">
                <stop stopColor="#8B4DFF" />
                <stop offset="0.5" stopColor="#7437E8" />
                <stop offset="1" stopColor="#4C2596" />
              </linearGradient>
            </defs>
            <path d="M382 416H642C664 416 678 430 678 452V466C678 482 670 494 656 499C660 520 716 536 716 596V712C716 780 678 814 612 814H412C346 814 308 780 308 712V596C308 536 364 520 368 499C354 494 346 482 346 466V452C346 430 360 416 382 416Z" />
          </svg>
          <svg viewBox="0 0 1024 1024" data-part="lid">
            <rect x="338" y="268" width="348" height="112" rx="38" />
          </svg>
        </div>
        <img data-part="logo" src={logo} alt="" />
      </div>
    </div>
  );
}
