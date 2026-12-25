/** Mirrors `crates/app/src/view.rs`. */
export type Icon =
  | { t: 'tile'; symbol: string; tint: string }
  | { t: 'symbol'; symbol: string }
  | { t: 'file'; key: string }
  | { t: 'emoji'; text: string }
  | { t: 'color'; css: string };

export interface Row {
  id: string;
  icon?: Icon;
  title: string;
  subtitle?: string;
  alias?: string;
  caps?: string[];
  trailing?: string;
  slot?: string;
  running?: boolean;
  card?: Card;
  style?: string;
}
/** Text in runs; true dims the words that only join the values. */
export type Runs = [string, boolean][];
export interface CalcCard {
  kind: 'calc';
  left?: Runs;
  right?: Runs;
  leftBadge?: string | null;
  rightBadge?: string | null;
  message?: string;
  loading?: boolean;
  rates?: { note: string; dated: boolean; refreshing: boolean; help: string };
}
export interface ColorCard {
  kind: 'color';
  left: Runs;
  leftBadge: string;
  css: string;
}
export type Card = CalcCard | ColorCard;

export interface Section {
  title?: string;
  subtitle?: string;
  configure?: string;
  rows: Row[];
}
export type Body =
  | { kind: 'list'; sections: Section[]; empty: string; detail?: { kind: string } & Record<string, unknown> }
  | { kind: 'grid'; sections: Section[]; empty: string; columns: number }
  | { kind: 'page'; page: string; data: unknown };

export interface MenuItem {
  title: string;
  symbol: string;
  detail: string | null;
  caps: string[];
  startsSection: boolean;
  sectionTitle: string | null;
  destructive: boolean;
  enabled: boolean;
  checked: boolean | null;
  submenu: boolean;
}
export interface Menu {
  anchor: string;
  header: string | null;
  items: MenuItem[];
  selection: number;
  placeholder: string;
  query: string;
  depth: number;
  token: number;
}
export interface PaletteView {
  rev: number;
  mode: string;
  symbol: string;
  placeholder: string;
  query: string;
  tokens: { focus: number; reset: number; follow: number; rewrite: number };
  visible: boolean;
  presentation: 'compactBar' | 'compactWidgets' | 'expanded';
  selection: number;
  rows: number;
  canGoBack: boolean;
  backHelp: string;
  clickSelects: boolean;
  dimmed: boolean;
  hidesField: boolean;
  quickAiHint: boolean;
  header: { id: string; title: string; icon: Icon; help: string; open: boolean }[];
  primary: { title: string; caps: string[]; enabled: boolean; destructive: boolean } | null;
  actions: boolean;
  menu: Menu | null;
  bar: { id: string; title: string; symbol: string }[];
  barSelection: number | null;
  draggable: boolean;
  bodyRev: number;
  body?: Body;
}
export interface Look {
  dark: boolean;
  translucent: boolean;
  highContrast: boolean;
  animations: boolean;
  scale: number;
  language: string;
}
