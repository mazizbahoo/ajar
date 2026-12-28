import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const root = join(process.cwd(), '..');
export const file = (path: string) => readFileSync(join(root, path), 'utf8');

export const brand = JSON.parse(file('brand.json')) as {
  name: string;
  tagline: string;
  urlScheme: string;
  executable: string;
  repository: string;
  copyright: string;
  accent: string;
  accentOnDark: string;
  websiteFonts: { heading: string; body: string; mono: string };
};
export const version = /^version = "(.+)"/m.exec(file('Cargo.toml'))![1]!;
export const isBeta = version.startsWith('0.');
export const releases = `${brand.repository}/releases`;
export const notice = `${brand.repository}/blob/main/NOTICE.md`;

/** Where Pages serves us: https://<owner>.github.io/<repository>. */
const [owner = '', repository = ''] = new URL(brand.repository).pathname.slice(1).split('/');
export const origin = `https://${owner.toLowerCase()}.github.io`;
export const base = process.env.NEXT_PUBLIC_BASE ?? '';
export const address = `${origin}/${repository}`;

/** The texts are written with the name and address as they are now; `brand.json` has the last word. */
export const branded = (text: string) =>
  text
    .replaceAll('https://github.com/mazizbahoo/ajar', brand.repository)
    .replaceAll('ajar://', `${brand.urlScheme}://`)
    .replace(/\bAjar\b/g, brand.name);
