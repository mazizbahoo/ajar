// Plays the core for the page: the same intents and the same views as `crates/app`, over a made-up computer.
import type { Bridge } from '../src/bridge';
import type { Body, ClipDetail, Icon, MenuItem, PaletteView, Row, Section } from '../src/types';
import catalog from '../../crates/core/data/emoji/catalog.txt?raw';
import entries from './entries.json';
import { answer } from './sums';

type Mode = 'launcher' | 'clipboard' | 'emoji';
interface Clip {
  id: string;
  text: string;
  from: string;
  css?: string;
  at: string;
  pinned?: boolean;
}
interface Act {
  title: string;
  symbol: string;
  caps?: string[];
  section?: boolean;
  destructive?: boolean;
  icon?: Icon;
  run: () => void;
}


const all: Section[] = entries as Section[];
const emoji = catalog
  .split('\n')
  .map((line) => line.split('|'))
  .filter((p) => p.length > 4)
  .map(([text, name, group, , words]) => ({ text: text!, name: name!, group: group!, words: words! }));
const GROUPS: [string, string][] = [
  ['sp', 'Smileys & People'],
  ['an', 'Animals & Nature'],
  ['fd', 'Food & Drink'],
  ['ac', 'Activity'],
  ['tp', 'Travel & Places'],
  ['ob', 'Objects'],
];
const COLUMNS = 8;

let clips: Clip[] = [
  { id: 'c1', text: 'The lid was already off when I got here.', from: 'Notepad', at: '9:41:12 AM' },
  { id: 'c2', text: '#A78BFA', css: '#a78bfa', from: 'Visual Studio Code', at: '9:38:50 AM' },
  { id: 'c3', text: 'https://github.com/mazizbahoo/ajar', from: 'Microsoft Edge', at: '9:30:07 AM' },
  { id: 'c4', text: 'winget list --upgrade-available', from: 'Windows Terminal', at: '9:12:44 AM' },
  { id: 'c5', text: 'Strawberry jam\n\n1 kg strawberries\n700 g sugar\n1 lemon\n\nSimmer until it sets on a cold plate.', from: 'Notepad', at: '8:55:31 AM' },
  { id: 'c6', text: 'export const clamp = (n: number, low: number, high: number) =>\n  Math.min(Math.max(n, low), high);', from: 'Visual Studio Code', at: '8:47:02 AM' },
];

const state = {
  mode: 'launcher' as Mode,
  query: '',
  selection: 0,
  favorites: [] as string[],
  menu: null as null | { anchor: string; header: string | null; acts: Act[]; query: string; selection: number; placeholder: string },
  tokens: { focus: 1, reset: 1, follow: 0, rewrite: 1, select: 0 },
  menus: 0,
  rev: 0,
  bodyRev: 0,
};
let listeners: ((event: string, payload: unknown) => void)[] = [];
let sections: Section[] = [];
let shown = { body: '', detail: '' };

let quiet = 0;
function say(text: string) {
  const box = document.querySelector('.demo-says') ?? document.body.appendChild(Object.assign(document.createElement('div'), { className: 'demo-says', role: 'status' }));
  box.textContent = text;
  box.toggleAttribute('data-on', true);
  clearTimeout(quiet);
  quiet = window.setTimeout(() => box.toggleAttribute('data-on', false), 2200);
}

/** Letters in order, better at the start of a word and side by side. Null when some are missing. */
function score(title: string, query: string): number | null {
  const [text, letters] = [title.toLowerCase(), query.toLowerCase().replace(/\s+/g, '')];
  if (text.startsWith(query.toLowerCase())) return 1000 - text.length;
  let [at, points, last] = [0, 0, -2];
  for (const letter of letters) {
    const starts = [...text.matchAll(/(?<=^|[^a-z0-9])[a-z0-9]/g)].map((m) => m.index).find((i) => i >= at && text[i] === letter);
    const next = text.indexOf(letter, at);
    if (next < 0) return null;
    const place = next === last + 1 ? next : (starts ?? next);
    points += place === last + 1 ? 12 : place === starts ? 10 : 1;
    last = place;
    at = place + 1;
  }
  return points - text.length / 10;
}

const everything = () => all.flatMap((s) => s.rows).filter((r, i, rows) => rows.findIndex((o) => o.id === r.id) === i);
function launcher(): Section[] {
  const query = state.query.trim();
  if (!query) {
    const favorites = state.favorites.map((id) => everything().find((r) => r.id === id)!);
    const rest = all.map((s) => ({ ...s, rows: s.rows.filter((r) => !state.favorites.includes(r.id)) })).filter((s) => s.rows.length);
    return favorites.length ? [{ title: 'Favorites', rows: favorites }, ...rest] : rest;
  }
  const lead: Section[] = [];
  const sum = answer(query);
  if (sum) {
    const card = { kind: 'calc' as const, left: [[sum.left, false]] as [string, boolean][], right: [[sum.right, false]] as [string, boolean][], leftBadge: sum.leftBadge, rightBadge: sum.rightBadge };
    lead.push({ title: 'Calculator', rows: [{ id: 'calc-card', title: '', card }] });
  } else if (/^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i.test(query)) {
    lead.push({ title: 'Color', rows: [{ id: 'color-card', title: '', card: { kind: 'color', left: [[query.toUpperCase(), false]], leftBadge: 'Hex', css: query } }] });
  }
  const found = everything()
    .map((row) => ({ row, points: score(row.title, query) }))
    .filter((f): f is { row: Row; points: number } => f.points !== null && f.points > 0)
    .sort((a, b) => b.points - a.points)
    .slice(0, 30)
    .map((f) => f.row);
  const use: Section = {
    title: `Use “${query}” with…`,
    rows: everything()
      .filter((r) => ['command:run-shell-command', 'command:define'].includes(r.id))
      .map((r) => ({ ...r, id: `fallback-${r.id}` })),
  };
  return [...lead, ...(found.length ? [{ title: 'Results', rows: found }] : []), use];
}
function clipboard(): Section[] {
  const query = state.query.trim().toLowerCase();
  const matching = clips.filter((c) => c.text.toLowerCase().includes(query));
  const rows = (list: Clip[]): Row[] =>
    list.map((c) => ({ id: c.id, icon: c.css ? { t: 'color', css: c.css } : { t: 'plain', symbol: 'doc.text' }, title: c.text.replace(/\s+/g, ' '), style: 'clip' }));
  return [
    { title: 'Pinned', rows: rows(matching.filter((c) => c.pinned)) },
    { title: 'Today', rows: rows(matching.filter((c) => !c.pinned)) },
  ].filter((s) => s.rows.length);
}
function symbols(): Section[] {
  const query = state.query.trim().toLowerCase();
  const rows = (list: typeof emoji): Row[] => list.map((e) => ({ id: e.name, title: e.text }));
  if (query) {
    const found = emoji.filter((e) => e.name.includes(query) || e.words.split(',').some((w) => w.startsWith(query))).slice(0, 96);
    return found.length ? [{ title: 'Results', subtitle: String(found.length), rows: rows(found) }] : [];
  }
  return GROUPS.map(([id]) => emoji.filter((e) => e.group === id).slice(0, 48))
    .map((list, i) => ({ title: GROUPS[i]![1], subtitle: String(list.length), rows: rows(list) }))
    .filter((s) => s.rows.length);
}

const rows = () => sections.flatMap((s) => s.rows);
const picked = (): Row | undefined => rows()[state.selection];
const file = (name: string): Icon => ({ t: 'file', key: name });

function enter(mode: Mode) {
  Object.assign(state, { mode, query: '', selection: 0, menu: null });
  state.tokens.focus++;
  state.tokens.reset++;
  state.tokens.rewrite++;
}
function copy(text: string, what: string) {
  void navigator.clipboard?.writeText(text).catch(() => {});
  say(what);
}
function run(row = picked()) {
  if (!row) return;
  const id = row.id.replace(/^fallback-/, '');
  if (state.mode === 'clipboard') return copy(clips.find((c) => c.id === row.id)!.text, 'Copied. In the app, this pastes into the window you came from.');
  if (state.mode === 'emoji') return copy(row.title, `Copied ${row.title}`);
  if (id === 'calc-card') return copy(answer(state.query)!.right, 'Copied Answer');
  if (id === 'color-card') return copy(state.query, 'Copied Color');
  if (id === 'command:clipboard-history') return enter('clipboard');
  if (id === 'command:search-emoji') return enter('emoji');
  say(row.trailing === 'Application' ? `In the app, this opens ${row.title}.` : `In the app, this runs “${row.title}”.`);
}

function acts(): Act[] {
  const row = picked();
  if (!row) return [];
  if (state.mode === 'clipboard') {
    const clip = clips.find((c) => c.id === row.id)!;
    return [
      { title: 'Paste to Notepad', symbol: 'doc.on.clipboard', icon: file('Notepad'), caps: ['↵'], run },
      { title: 'Copy to Clipboard', symbol: 'doc.on.doc', caps: ['Ctrl', '↵'], run },
      { title: clip.pinned ? 'Unpin Entry' : 'Pin Entry', symbol: clip.pinned ? 'pin.slash' : 'pin', caps: ['Ctrl', '.'], section: true, run: () => void (clip.pinned = !clip.pinned) },
      { title: 'Delete Entry', symbol: 'trash', caps: ['Ctrl', 'Alt', 'X'], section: true, destructive: true, run: () => void (clips = clips.filter((c) => c !== clip)) },
    ];
  }
  if (state.mode === 'emoji') {
    return [
      { title: 'Paste to Notepad', symbol: 'doc.on.clipboard', icon: file('Notepad'), caps: ['↵'], run },
      { title: 'Copy to Clipboard', symbol: 'doc.on.doc', caps: ['Ctrl', '↵'], run },
    ];
  }
  if (row.card) return [{ title: primary()!, symbol: 'doc.on.doc', caps: ['↵'], run }];
  const isFavorite = state.favorites.includes(row.id);
  return [
    { title: primary()!, symbol: row.trailing === 'Application' ? 'macwindow' : 'list.dash.header.rectangle', caps: ['↵'], run },
    {
      title: isFavorite ? 'Remove from Favorites' : 'Add to Favorites',
      symbol: isFavorite ? 'star.slash' : 'star',
      caps: ['Ctrl', 'Shift', 'F'],
      section: true,
      run: () => {
        state.favorites = isFavorite ? state.favorites.filter((id) => id !== row.id) : [...state.favorites, row.id];
        Object.assign(state, { query: '', selection: 0 });
        state.tokens.rewrite++;
      },
    },
    { title: 'Copy Deeplink', symbol: 'link', caps: ['Ctrl', 'Shift', 'C'], run: () => copy(`ajar://${row.id.replace(':', '/')}`, 'Copied Deeplink') },
  ];
}
function primary(): string | null {
  const row = picked();
  if (!row) return null;
  if (state.mode !== 'launcher') return 'Paste to Notepad';
  if (row.card) return row.card.kind === 'color' ? 'Copy Color' : 'Copy Answer';
  return { Application: 'Open Application', 'System Setting': 'Open System Setting', 'System Action': 'Run System Action' }[row.trailing ?? ''] ?? 'Run Command';
}
function open(anchor: string, header: string | null, list: Act[]) {
  state.menu = state.menu?.anchor === anchor ? null : { anchor, header, acts: list, query: '', selection: 0, placeholder: 'Search for actions…' };
  state.menus++;
}
const actions = () => picked() && open('actions', state.mode === 'emoji' ? picked()!.id : picked()!.title || primary(), acts());
const appMenu = () =>
  open('app', null, [
    { title: 'About Ajar', symbol: 'info.circle', run: () => window.open('https://github.com/mazizbahoo/ajar', '_blank', 'noopener') },
    { title: 'Settings…', symbol: 'gearshape', caps: ['Ctrl', ','], run: () => say('In the app, this opens Settings.') },
  ]);
const listed = () => state.menu!.acts.filter((a) => a.title.toLowerCase().includes(state.menu!.query.trim().toLowerCase()));
function runAct(i: number) {
  const act = listed()[i];
  state.menu = null;
  state.tokens.focus++;
  act?.run();
}

function detail(): ClipDetail | null {
  const clip = state.mode === 'clipboard' && clips.find((c) => c.id === picked()?.id);
  if (!clip) return null;
  const words = clip.text.trim().split(/\s+/).length;
  const source = { label: 'Source', value: clip.from, icon: file(clip.from) };
  const size = clip.css ? [] : [{ label: 'Characters', value: String(clip.text.length) }, { label: 'Words', value: String(words) }];
  return {
    kind: 'clip',
    id: clip.id,
    title: 'Information',
    stage: clip.css ? { t: 'color', css: clip.css, text: clip.text } : { t: 'text', text: clip.text },
    info: [source, { label: 'Type', value: clip.css ? 'Color' : clip.text.startsWith('https://') ? 'Link' : 'Text' }, ...size, { label: 'Copied', value: `Today at ${clip.at}` }],
  };
}

function publish() {
  sections = { launcher, clipboard, emoji: symbols }[state.mode]();
  const count = rows().length;
  state.selection = Math.max(0, Math.min(state.selection, count - 1));
  const body: Body = state.mode === 'emoji' ? { kind: 'grid', sections, empty: 'No emoji found', columns: COLUMNS } : { kind: 'list', sections, empty: state.mode === 'clipboard' ? 'No entries found' : 'No apps found' };
  const beside = detail();
  const [bodyText, detailText] = [JSON.stringify(body), JSON.stringify(beside)];
  const isNew = bodyText !== shown.body;
  if (isNew) state.bodyRev++;
  const title = primary();
  const menu = state.menu;
  const items: MenuItem[] = (menu ? listed() : []).map((a) => ({
    title: a.title,
    symbol: a.symbol,
    icon: a.icon ?? null,
    detail: null,
    caps: a.caps ?? [],
    startsSection: a.section ?? false,
    sectionTitle: null,
    destructive: a.destructive ?? false,
    enabled: true,
    checked: null,
    submenu: false,
  }));
  const view: PaletteView = {
    rev: ++state.rev,
    mode: state.mode,
    symbol: { launcher: 'magnifyingglass', clipboard: 'doc.on.doc', emoji: 'face.smiling' }[state.mode],
    placeholder: { launcher: 'Search for apps and commands…', clipboard: 'Type to filter entries…', emoji: 'Search emoji and symbols…' }[state.mode],
    query: state.query,
    tokens: { ...state.tokens },
    visible: true,
    presentation: 'expanded',
    selection: state.selection,
    rows: count,
    canGoBack: state.mode !== 'launcher',
    backHelp: 'Esc to go back',
    clickSelects: state.mode !== 'launcher',
    dimmed: false,
    hidesField: false,
    quickAiHint: false,
    strip: null,
    header: [],
    primary: title ? { title, caps: ['↵'], enabled: true, destructive: false } : null,
    actions: count > 0,
    menu: menu ? { anchor: menu.anchor, header: menu.header, items, selection: menu.selection, placeholder: menu.placeholder, query: menu.query, depth: 0, token: state.menus } : null,
    bar: [],
    barSelection: null,
    widget: null,
    update: null,
    draggable: false,
    bodyRev: state.bodyRev,
    ...(isNew && { body }),
    ...(detailText !== shown.detail && { detail: beside }),
  };
  shown = { body: bodyText, detail: detailText };
  listeners.forEach((hear) => hear('palette', view));
}

const wrap = (at: number, count: number) => (count ? (at + count) % count : 0);
/** Up and down in the grid keep the column, across its sections. */
function inGrid(step: number): number {
  let start = 0;
  const lines = sections.flatMap((s) => {
    const from = start;
    start += s.rows.length;
    return Array.from({ length: Math.ceil(s.rows.length / COLUMNS) }, (_, i) => ({ from: from + i * COLUMNS, count: Math.min(COLUMNS, s.rows.length - i * COLUMNS) }));
  });
  const line = lines.findIndex((l) => state.selection >= l.from && state.selection < l.from + l.count);
  const next = lines[line + step];
  return next && line >= 0 ? next.from + Math.min(state.selection - lines[line]!.from, next.count - 1) : state.selection;
}
function back() {
  if (state.menu) {
    state.menu = null;
    state.tokens.focus++;
  } else if (state.query) {
    Object.assign(state, { query: '', selection: 0 });
    state.tokens.rewrite++;
  } else if (state.mode !== 'launcher') enter('launcher');
}
interface Key {
  key: string;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
}
function key({ key, ctrl, alt, shift }: Key) {
  const letter = key.toLowerCase();
  if (ctrl && !alt && !shift && letter === 'k') return actions() ?? undefined;
  if (key === 'Escape') return back();
  if (state.menu) {
    const count = listed().length;
    if (key === 'ArrowDown') state.menu.selection = wrap(state.menu.selection + 1, count);
    if (key === 'ArrowUp') state.menu.selection = wrap(state.menu.selection - 1, count);
    if (key === 'Enter') runAct(state.menu.selection);
    return;
  }
  if (key === 'Backspace') return state.mode === 'launcher' ? undefined : enter('launcher');
  if (ctrl || alt) {
    const chord = [ctrl && 'Ctrl', alt && 'Alt', shift && 'Shift', key === 'Enter' ? '↵' : key.toUpperCase()].filter(Boolean).join();
    return acts().find((a) => a.caps?.join() === chord)?.run();
  }
  const count = rows().length;
  if (key === 'Enter') return run();
  if (state.mode === 'emoji') {
    if (key === 'ArrowDown') state.selection = inGrid(1);
    if (key === 'ArrowUp') state.selection = inGrid(-1);
    if (key === 'ArrowRight') state.selection = Math.min(count - 1, state.selection + 1);
    if (key === 'ArrowLeft') state.selection = Math.max(0, state.selection - 1);
  } else {
    if (key === 'ArrowDown') state.selection = wrap(state.selection + 1, count);
    if (key === 'ArrowUp') state.selection = wrap(state.selection - 1, count);
  }
  state.tokens.follow++;
}

const intents: Record<string, (args: never) => void> = {
  ready: () => (shown = { body: '', detail: '' }),
  query: ({ text }: { text: string }) => Object.assign(state, { query: text, selection: 0, menu: null }) && void state.tokens.reset++,
  key,
  back,
  activate: ({ i, twice }: { i: number; twice: boolean }) => {
    state.selection = i;
    if (state.mode === 'launcher' || twice) run();
  },
  actionsAt: ({ i }: { i: number }) => {
    state.selection = i;
    actions();
  },
  actions: () => void actions(),
  appMenu,
  primary: () => run(),
  menuClose: () => void (state.menu = null),
  menuBack: () => void (state.menu = null),
  menuHover: ({ i }: { i: number }) => void (state.menu && (state.menu.selection = i)),
  menuQuery: ({ text }: { text: string }) => void (state.menu && Object.assign(state.menu, { query: text, selection: 0 })),
  menuRun: ({ i }: { i: number }) => runAct(i),
};

const tints = ['#2563eb', '#0f9d76', '#d9480f', '#7048e8', '#c2255c', '#0c8599', '#5c7a12', '#495057'];
function tile(name: string): string {
  const color = tints[[...name].reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 997, 7) % tints.length];
  const letter = name[0]!.toUpperCase();
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="4" y="4" width="56" height="56" rx="14" fill="${color}"/><text x="32" y="43" fill="#fff" font-family="Segoe UI,Inter,sans-serif" font-size="31" font-weight="600" text-anchor="middle">${letter}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

export const demo: Bridge = {
  async invoke<T>(command: string, args?: unknown) {
    const intent = intents[command.replace('palette.', '')];
    if (intent) {
      intent((args ?? {}) as never);
      publish();
    }
    return undefined as T;
  },
  listen(handler) {
    listeners.push(handler);
    return () => void (listeners = listeners.filter((l) => l !== handler));
  },
  iconUrl: tile,
  mediaUrl: () => '',
};
