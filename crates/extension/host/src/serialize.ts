// The top screen as JSON. Rows are kept as text once made, and sent once: a message names the rest by their numbers.
import { colour, image } from './image';
import { pathOf } from './calls';
import { keysOf } from './shortcut';
import type { Node } from './reconciler';

const SCREENS = new Set(['list', 'grid', 'detail', 'form', 'menu-bar']);
const kids = (n: Node) => n.children.filter((c) => !c.hidden);
/** Children by type, wherever an extension's own components put them. */
function* walk(n: Node, stop: (c: Node) => boolean): Generator<Node> {
  for (const c of kids(n)) {
    if (stop(c)) yield c;
    else if (c.type !== 'slot') yield* walk(c, stop);
  }
}
export const ordered = (n: Node, type = 'field') => [...walk(n, (c) => c.type === type)];
const slot = (n: Node, name: string) => n.children.find((c) => c.type === 'slot' && c.props.name === name);
const inSlot = (n: Node, name: string, type: string) => {
  const s = slot(n, name);
  return s && [...walk(s, (c) => c.type === type)][0];
};
const text = (v: unknown) => (v === undefined || v === null || v === false ? undefined : String(v));
/** An extension may leave out what the types demand. */
const filled = (v: unknown) => text(v) || undefined;
const date = (v: unknown) => {
  const d = v instanceof Date ? v : typeof v === 'string' || typeof v === 'number' ? new Date(v) : undefined;
  return d && !Number.isNaN(d.getTime()) ? d.getTime() : undefined;
};

// ---- Actions

const heading = (n: Node) => ({ title: filled(n.props.title), subtitle: filled(n.props.subtitle) });
/** Loose children stand together in sections without a title, in between those with one. */
function sections<T>(n: Node, type: (c: Node) => boolean, make: (c: Node) => T, about: (s: Node) => object = heading) {
  const all: { title?: string; items: T[] }[] = [];
  let loose: T[] | undefined;
  for (const c of walk(n, (c) => type(c) || c.type === 'section')) {
    if (c.type === 'section') {
      loose = undefined;
      all.push({ ...about(c), items: [...walk(c, type)].map(make) });
    } else {
      if (!loose) all.push({ items: (loose = []) });
      loose.push(make(c));
    }
  }
  return all.filter((s) => s.items.length);
}
const isAction = (c: Node) => c.type === 'action' || c.type === 'submenu';
const action = (n: Node): object => ({
  key: n.id,
  title: text(n.props.title) ?? '',
  icon: image(n.props.icon),
  destructive: n.props.style === 'destructive' || undefined,
  submits: n.props.submits,
  shortcut: keysOf(n.props.shortcut),
  ...(n.type === 'submenu' && {
    submenu: sections(n, isAction, action),
    loading: !!n.props.isLoading || undefined,
    opens: !!n.props.onOpen || undefined,
  }),
});
const panel = (n: Node) => {
  const p = inSlot(n, 'actions', 'panel');
  const s = p && sections(p, isAction, action);
  return s?.length ? { title: filled(p!.props.title), sections: s } : undefined;
};

// ---- Details

const isFact = (c: Node) => ['label', 'link', 'tags', 'separator'].includes(c.type);
const fact = (n: Node) => {
  const { title, text: t, target, icon } = n.props;
  const valued = t && typeof t === 'object' ? t : { value: t };
  if (n.type === 'separator') return { kind: 'separator' };
  if (n.type === 'link') return { kind: 'link', title: text(title) ?? '', text: text(t) ?? '', target: text(target) ?? '' };
  if (n.type === 'label')
    return { kind: 'label', title: text(title) ?? '', text: filled(valued.value), colour: colour(valued.color), icon: image(icon) };
  const tags = ordered(n, 'tag').map((c) => ({
    text: filled(c.props.text),
    colour: colour(c.props.color),
    icon: image(c.props.icon),
    key: c.props.onAction ? c.id : undefined,
  }));
  return { kind: 'tags', title: text(title) ?? '', tags };
};
const facts = (n: Node) => {
  const m = inSlot(n, 'metadata', 'metadata');
  return m && [...walk(m, isFact)].map(fact);
};
const detail = (n: Node) => ({
  markdown: filled(n.props.markdown),
  metadata: facts(n),
  loading: !!n.props.isLoading || undefined,
});

// ---- Rows

const tipped = (v: any) => (v && typeof v === 'object' && 'value' in v ? v : { value: v });
function accessory(a: any) {
  if (!a || typeof a !== 'object') return undefined;
  const { value, color } = tipped(a.tag ?? a.date ?? a.text);
  const at = value instanceof Date || (a.date !== undefined && a.date !== null) ? date(value) : undefined;
  const made = {
    text: at === undefined ? filled(value) : undefined,
    date: at,
    tag: (a.tag !== undefined && a.tag !== null) || undefined,
    colour: colour(color),
    icon: image(a.icon),
    tip: filled(a.tooltip),
  };
  return made.text || made.date !== undefined || made.icon ? made : undefined;
}
const row = (n: Node) => {
  const p = n.props;
  const [title, subtitle] = [tipped(p.title), tipped(p.subtitle)];
  const icon = p.icon && typeof p.icon === 'object' && 'value' in p.icon ? p.icon : { value: p.icon };
  const older = p.accessoryTitle || p.accessoryIcon ? [{ text: p.accessoryTitle, icon: p.accessoryIcon }] : [];
  const shown = inSlot(n, 'detail', 'detail');
  return {
    title: text(title.value) ?? '',
    tip: filled(title.tooltip),
    subtitle: filled(subtitle.value),
    icon: image(icon.value),
    accessories: [...(p.accessories ?? []), ...older].map(accessory).filter(Boolean),
    detail: shown && detail(shown),
  };
};
const cell = (n: Node) => {
  const p = n.props;
  const c = p.content && typeof p.content === 'object' && 'value' in p.content ? p.content : { value: p.content };
  const plain = c.value && typeof c.value === 'object' && 'color' in c.value ? colour(c.value.color) : undefined;
  return {
    title: filled(p.title) ?? '',
    subtitle: filled(p.subtitle),
    tip: filled(c.tooltip),
    icon: plain ? undefined : image(c.value),
    colour: plain,
    accessories: [p.accessory].map(accessory).filter(Boolean),
  };
};
/** The app hears about this one by its id, or by its number if it has none. */
export const nameOf = (n: Node) => (n.props.id === undefined ? String(n.id) : String(n.props.id));
const item = (n: Node, draw: (n: Node) => object) =>
  (n.json ??= JSON.stringify({
    key: n.id,
    id: nameOf(n),
    keywords: n.props.keywords?.map(String),
    quickLook: n.props.quickLook?.path && pathOf(n.props.quickLook.path),
    actions: panel(n),
    ...draw(n),
  }));

// ---- Fields

export function valueOf(n: Node): unknown {
  const { props, held } = n;
  if (props.value !== undefined) return props.value;
  if (held) return held.value;
  if (props.defaultValue !== undefined) return props.defaultValue;
  if (props.kind === 'dropdown') return ordered(n, 'option')[0]?.props.value;
  return { checkbox: false, date: null, tags: [], files: [] }[props.kind as string] ?? '';
}
/** `lasting` ones are written to a file, where no password belongs. */
export const valuesOf = (form: Node, lasting = false) =>
  Object.fromEntries(ordered(form).filter((f) => !lasting || f.props.kind !== 'password').map((f) => [f.props.id, valueOf(f)]));
const option = (n: Node) => ({
  value: String(n.props.value),
  title: text(n.props.title) ?? '',
  icon: image(n.props.icon),
  keywords: n.props.keywords?.map(String),
});
const options = (n: Node) => sections(n, (c) => c.type === 'option', option);
const formItem = (n: Node) => {
  const p = n.props;
  if (n.type === 'separator') return { kind: 'separator' };
  if (n.type === 'description') return { kind: 'description', title: filled(p.title), text: text(p.text) ?? '' };
  const value = valueOf(n);
  return {
    kind: p.kind,
    key: n.id,
    id: String(p.id),
    title: filled(p.title),
    info: filled(p.info),
    error: filled(p.error),
    placeholder: filled(p.placeholder),
    label: filled(p.label),
    autoFocus: !!p.autoFocus || undefined,
    value: p.kind === 'date' ? (date(value) ?? null) : value,
    seq: n.seq ?? 0,
    reset: n.reset,
    ...(['dropdown', 'tags'].includes(p.kind) && { options: options(n) }),
    ...(p.kind === 'date' && { time: p.type !== 'date', min: date(p.min), max: date(p.max) }),
    ...(p.kind === 'files' && {
      files: p.canChooseFiles !== false,
      folders: !!p.canChooseDirectories,
      hidden: !!p.showHiddenFiles,
      several: p.allowMultipleSelection !== false,
    }),
    markdown: p.enableMarkdown || undefined,
  };
};

// ---- Screens

const search = (n: Node) => {
  const p = n.props;
  const filters = p.filtering ?? p.enableFiltering ?? !p.onSearchTextChange;
  const d = inSlot(n, 'searchBarAccessory', 'dropdown');
  return {
    placeholder: filled(p.searchBarPlaceholder),
    text: p.searchText === undefined ? undefined : String(p.searchText),
    seq: n.seq ?? 0,
    filters: !!filters,
    keepsOrder: !!p.filtering?.keepSectionOrder || undefined,
    throttle: !!p.throttle || undefined,
    listens: !!p.onSearchTextChange || undefined,
    dropdown: d && {
      key: d.id,
      tip: filled(d.props.tooltip),
      placeholder: filled(d.props.placeholder),
      // Before anything is chosen, the first one is.
      value: text(d.props.value ?? d.held?.value ?? ordered(d, 'option')[0]?.props.value),
      sections: options(d),
    },
  };
};
const empty = (n: Node) => {
  const [e] = ordered(n, 'empty');
  return (
    e && { title: filled(e.props.title), text: filled(e.props.description), icon: image(e.props.icon), actions: panel(e) }
  );
};
const isItem = (c: Node) => c.type === 'item';
const shape = (p: Record<string, any>) => ({
  columns: p.columns,
  aspect: p.aspectRatio && String(p.aspectRatio),
  fit: p.fit,
  inset: p.inset,
});
const rows = (n: Node) => {
  const draw = n.type === 'grid' ? cell : row;
  const items: Record<number, string> = {};
  const all = sections(
    n,
    isItem,
    (c) => {
      items[c.id] = item(c, draw);
      return c.id;
    },
    (s) => ({ ...heading(s), ...(n.type === 'grid' && shape(s.props)) }),
  );
  return { items, all };
};
const menuItem = (n: Node): object => {
  if (n.type === 'separator') return { separator: true };
  const p = n.props;
  return {
    title: text(p.title) ?? '',
    subtitle: filled(p.subtitle),
    icon: image(p.icon),
    shortcut: keysOf(p.shortcut),
    enabled: n.type === 'submenu' || !!p.onAction,
    ...(n.type === 'submenu' && { items: menu(n) }),
  };
};
const isMenuPart = (c: Node) => ['item', 'submenu', 'separator'].includes(c.type);
export const menu = (n: Node): object[] => sections(n, isMenuPart, menuItem);
/** The item at a place that `menu` gave it. */
export function menuAt(n: Node, path: number[]): Node | undefined {
  const flat = sections(n, isMenuPart, (c) => c).flatMap((s) => s.items);
  const [first, ...rest] = path;
  const found = flat[first!];
  return found && rest.length ? menuAt(found, rest) : found;
}
export const mainOf = (root: Node) => [...walk(root, (c) => SCREENS.has(c.type))][0];

/** What the app has of this screen, so that it isn't sent again. */
let sent = { screen: 0, items: new Map<number, string>() };
export const resend = () => void (sent = { screen: 0, items: new Map() });
export function screen(root: Node, depth: number): string {
  // The app forgets a screen's rows with the next screen, whatever that one shows.
  if (sent.screen !== root.id) sent = { screen: root.id, items: new Map() };
  const n = mainOf(root);
  const base = { screen: root.id, depth, kind: n?.type ?? 'blank', key: n?.id };
  if (!n) return JSON.stringify(base);
  const p = n.props;
  const head = { ...base, title: filled(p.navigationTitle), loading: !!p.isLoading || undefined, actions: panel(n) };
  if (n.type === 'detail') return JSON.stringify({ ...head, detail: detail(n) });
  if (n.type === 'menu-bar')
    return JSON.stringify({ ...head, title: filled(p.title), tip: filled(p.tooltip), icon: image(p.icon), menu: menu(n) });
  if (n.type === 'form') {
    const link = inSlot(n, 'searchBarAccessory', 'link-accessory')?.props;
    const fields = [...walk(n, (c) => ['field', 'description', 'separator'].includes(c.type))].map(formItem);
    return JSON.stringify({ ...head, fields, link: link && { text: text(link.text), target: text(link.target) } });
  }
  const { items, all } = rows(n);
  const fresh: string[] = [];
  const kept = new Map<number, string>();
  for (const [id, json] of Object.entries(items)) {
    kept.set(+id, json);
    if (sent.items.get(+id) !== json) fresh.push(json);
  }
  sent.items = kept;
  const rest = JSON.stringify({
    ...head,
    search: search(n),
    empty: empty(n),
    sections: all,
    selected: p.selectedItemId === undefined ? undefined : String(p.selectedItemId),
    hearsSelection: !!p.onSelectionChange || undefined,
    more: p.pagination?.hasMore || undefined,
    showsDetail: !!p.isShowingDetail || undefined,
    ...(n.type === 'grid' && { shape: { ...shape(p), columns: p.columns ?? { small: 8, medium: 5, large: 3 }[p.itemSize as string] } }),
  });
  return `${rest.slice(0, -1)},"items":[${fresh.join(',')}]}`;
}
