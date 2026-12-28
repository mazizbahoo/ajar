import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { branded } from './site';

/** The pages in reading order. One that is missing here or on disk stops the build. */
const ORDER: [string, string[]][] = [
  ['Start', ['index', 'install', 'palette', 'permissions']],
  ['Launcher', ['launcher', 'launcher/aliases', 'launcher/favorites', 'launcher/fallbacks', 'launcher/commands', 'launcher/quicklinks', 'launcher/widgets', 'launcher/system-actions', 'launcher/system-settings', 'launcher/uninstall']],
  ['Features', ['features/clipboard', 'features/calculator', 'features/snippets', 'features/notes', 'features/file-search', 'features/emoji', 'features/dictionary', 'features/dictation', 'features/calendar', 'features/camera', 'features/sync']],
  ['Windows', ['features/window-management', 'features/window-layouts', 'features/rooms', 'features/navigation']],
  ['AI', ['ai', 'ai/quick-actions', 'ai/mcp']],
  ['Extensions', ['extensions', 'extensions/installing', 'extensions/customising', 'extensions/compatibility']],
  ['Reference', ['reference/shortcuts', 'reference/hotkeys', 'reference/settings', 'reference/backup', 'reference/import-from-raycast', 'reference/deeplinks', 'reference/updates']],
];

export interface Doc {
  path: string;
  href: string;
  group: string;
  title: string;
  description: string;
  body: string;
}

function read(path: string, group: string): Doc {
  const folder = join(process.cwd(), 'content/docs');
  const place = [`${path}.md`, `${path}/index.md`].map((p) => join(folder, p)).find((p) => existsSync(p));
  if (!place) throw new Error(`No docs page for ${path}`);
  const m = /^---\ntitle: (.+)\ndescription: (.+)\n---\n([\s\S]*)$/.exec(readFileSync(place, 'utf8'));
  if (!m) throw new Error(`${place} needs a title and a description`);
  const [title, description] = [m[1]!, m[2]!].map((t) => branded(t));
  return { path: path === 'index' ? '' : path, href: path === 'index' ? '/docs/' : `/docs/${path}/`, group, title: title!, description: description!, body: m[3]! };
}
export const docs = ORDER.flatMap(([group, paths]) => paths.map((p) => read(p, group)));
export const groups = ORDER.map(([name]) => ({ name, pages: docs.filter((d) => d.group === name) }));
