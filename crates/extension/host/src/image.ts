// Every way an extension can name a picture, as one shape the app can draw.
import { existsSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import icons from './icons.json';
import { launch } from './launch';

export interface Source {
  /** One of the built-in icons. */
  icon?: string;
  file?: string;
  url?: string;
  text?: string;
  /** The icon Windows shows for this file. */
  of?: string;
}
export interface Picture extends Source {
  /** For the other theme, when it differs. */
  dark?: Source;
  tint?: Colour;
  mask?: string;
  fallback?: Source;
}
export type Colour = string | { light: string; dark: string };

const known = new Set(Object.values(icons));
const asset = (name: string, dark: boolean) => {
  if (!dark) return join(launch.assets, name);
  const dot = name.lastIndexOf('.');
  const twin = dot > 0 ? join(launch.assets, `${name.slice(0, dot)}@dark${name.slice(dot)}`) : '';
  return twin && existsSync(twin) ? twin : join(launch.assets, name);
};
function source(s: unknown, dark: boolean): Source | undefined {
  if (s instanceof URL) s = s.protocol === 'file:' ? fileURLToPath(s) : s.href;
  if (typeof s !== 'string' || !s) return undefined;
  if (known.has(s)) return { icon: s };
  if (/^(https?|data):/i.test(s)) return { url: s };
  if (s.startsWith('file://')) return { file: fileURLToPath(s) };
  if (isAbsolute(s)) return { file: s };
  const file = asset(s, dark);
  if (existsSync(file)) return { file };
  // An emoji, or a name that leads nowhere, which is then no picture at all.
  return /\p{Extended_Pictographic}|\p{Regional_Indicator}|[0-9#*]\u{FE0F}?\u{20E3}/u.test(s) ? { text: s } : undefined;
}
const both = (s: any): { light?: Source; dark?: Source } =>
  s && typeof s === 'object' && !(s instanceof URL)
    ? { light: source(s.light, false), dark: source(s.dark, true) }
    : { light: source(s, false), dark: source(s, true) };

export function colour(c: any): Colour | undefined {
  if (!c) return undefined;
  if (typeof c === 'string') return c;
  if (typeof c.light === 'string') return { light: c.light, dark: c.dark ?? c.light };
  return undefined;
}
export function image(i: any): Picture | undefined {
  if (i === undefined || i === null || i === '') return undefined;
  if (typeof i === 'object' && !(i instanceof URL)) {
    if ('fileIcon' in i) return { of: String(i.fileIcon) };
    if ('light' in i && !('source' in i)) return image({ source: i });
    if (!('source' in i)) return undefined;
    const nested = i.source && typeof i.source === 'object' && 'source' in i.source ? i.source.source : i.source;
    const { light, dark } = both(nested);
    const fallback = i.fallback ? both(i.fallback) : undefined;
    const spare = launch.dark ? fallback?.dark : fallback?.light;
    if (!light && !dark && !spare) return undefined;
    return {
      ...(light ?? dark ?? spare),
      dark: same(light, dark) ? undefined : dark,
      tint: colour(i.tintColor),
      mask: i.mask ?? undefined,
      fallback: spare,
    };
  }
  const { light, dark } = both(i);
  return light || dark ? { ...(light ?? dark), dark: same(light, dark) ? undefined : dark } : undefined;
}
const same = (a?: Source, b?: Source) => JSON.stringify(a) === JSON.stringify(b);
