// The shapes of Phosphor's icons, for the scripts that write them into the pages.
import { existsSync, readFileSync } from 'node:fs';

const assets = new URL('../node_modules/@phosphor-icons/core/assets/', import.meta.url);
const file = (name, weight) => new URL(`${weight}/${name}${weight === 'regular' ? '' : `-${weight}`}.svg`, assets);
export const has = (name) => existsSync(file(name, 'regular'));
/** One icon as path data on a 256 × 256 field. */
export function shape(name, weight) {
  const svg = readFileSync(file(name, weight), 'utf8');
  const paths = [...svg.matchAll(/<path d="([^"]+)"\/>/g)].map((m) => m[1]);
  const drawn = svg.match(/<(?!svg|\/svg)[^>]+>/g) ?? [];
  if (!paths.length || drawn.length !== paths.length) throw new Error(`${name} in ${weight} is drawn with more than paths`);
  return paths.join('');
}
/** `names` as the source of an object: each name with its shape in each of `weights`. */
export const table = (names, weights) => names.map((n) => `  '${n}': [${weights.map((w) => `'${shape(n, w)}'`).join(', ')}],`).join('\n');
