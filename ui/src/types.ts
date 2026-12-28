import type { DetailData, Drawn, Picture } from './extensions/types';

/** Mirrors `crates/app/src/view.rs`. */
export type Icon =
  | { t: 'tile'; symbol: string; tint: string }
  | { t: 'symbol'; symbol: string }
  | { t: 'file'; key: string }
  | { t: 'emoji'; text: string }
  | { t: 'color'; css: string }
  | { t: 'plain'; symbol: string }
  | { t: 'picture'; key: string; symbol: string }
  | { t: 'preview'; url: string }
  | { t: 'brand'; name: string }
  | { t: 'drawn'; picture: Picture };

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
  /** A small glyph before the shortcut. */
  badge?: string;
  /** Dimmed, right before the title. */
  prefix?: string;
  /** Its place among what was picked, from 1. Nothing picked is 0. */
  place?: number;
  /** A box in place of the icon, and why it can't be ticked. */
  check?: { on: boolean; locked?: string };
  /** Dimmed, after the subtitle. */
  note?: string;
  /** It can be carried into another app. */
  drags?: boolean;
  /** When it was, in seconds; its time stands at the end. */
  at?: number;
  meeting?: Meeting;
}
/** What a meeting's row says besides its title. */
export interface Meeting {
  color: string | null;
  range: string;
  is_live: boolean;
  pill: string | null;
  is_imminent: boolean;
  /** The longest texts the pill can have: their room is always kept. */
  room: [string, string];
}
export interface MeetingCard {
  kind: 'meeting';
  symbol: string;
  title: string;
  color: string | null;
  subtitle: string;
  countdown: string;
}
export interface MeetingPage {
  id: string;
  symbol: string;
  title: string;
  color: string | null;
  says: string;
  location: string | null;
  notes: string | null;
  attendees: { name: string; symbol: string; tone: string; says: string; role: string | null }[];
  words: { attendees: string; notes: string };
}
/** What stands where rows would be. */
export type Empty = string | { text: string; detail: string; symbol: string };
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
export type Card = CalcCard | ColorCard | MeetingCard | { kind: 'widgets' };

export interface Section {
  title?: string;
  subtitle?: string;
  configure?: string;
  rows: Row[];
}
export type Body =
  | { kind: 'list'; sections: Section[]; empty: Empty }
  | { kind: 'grid'; sections: Section[]; empty: string; columns: number }
  | { kind: 'page'; page: 'form'; data: FormPage }
  | { kind: 'page'; page: 'extension'; data: Drawn }
  | { kind: 'page'; page: 'chat'; data: QuickChat }
  | { kind: 'page'; page: 'dictionary'; data: DictionaryEntry }
  | { kind: 'page'; page: 'meeting'; data: MeetingPage };
export type DictionaryRun = { text: string; style: 'plain' | 'example' | 'label' | 'strong' | 'italic' };
export type DictionaryBlock =
  | { kind: 'headword'; word: string; homograph: string | null; pronunciation: string | null }
  | { kind: 'sense'; number: string | null; runs: DictionaryRun[] }
  | { kind: 'section'; title: string }
  | { kind: 'partOfSpeech' | 'subsense' | 'note' | 'paragraph'; runs: DictionaryRun[] };
export interface DictionaryEntry {
  term: string;
  blocks: DictionaryBlock[];
}
/** Quick AI, as far as the chat itself doesn't tell it. */
export interface QuickChat {
  empty: { message: string | null } | null;
  server: string | null;
  attached: { symbol: string; more: number; names: string } | null;
}
export type FormField = { id: string; title: string } & (
  | { kind: 'text'; value: string; placeholder: string; label: string; hint: string; button?: { id: string; title: string }; note?: string; icon?: { id: string; symbol: string; label: string; help: string; open: boolean } }
  | { kind: 'area'; value: string; label: string; note?: string; menu?: { id: string; title: string }; menuOpen?: boolean; single?: boolean; code?: boolean; preview?: { text: string; symbol?: string; warns?: boolean } | null }
  | { kind: 'check'; value: boolean; hint: string }
  | { kind: 'note'; text: string }
  | { kind: 'arguments'; rows: { id: string; value: string; optional: boolean }[]; full: boolean; note: string; words: { name: string; optional: string; remove: string; add: string } }
  | { kind: 'choice'; value: string; icon: Icon | null; open: boolean }
  | { kind: 'group'; fields: FormField[] }
);
export interface FormPage {
  id: string;
  /** Titles stand left of their fields, in one column. */
  layout?: 'rows';
  columns: FormField[][];
  /** Goes in at the caret, or in place of everything, once for every `n`. */
  insert: { field: string; text: string; n: number; whole?: boolean } | null;
  /** Where the caret goes, once for every `n`. */
  focus?: { field: string; n: number };
  error: string | null;
  disabled: boolean;
}

export type ClipStage =
  | { t: 'text'; text: string }
  | { t: 'color'; css: string; text: string }
  | { t: 'picture'; key: string; symbol: string }
  | { t: 'media'; id: string; key: string; audio: boolean }
  | { t: 'pdf'; key: string; pages: [number, number][] }
  | { t: 'folder' }
  | { t: 'symbol'; symbol: string }
  | { t: 'none' }
  | { t: 'missing'; text: string };
export interface ClipDetail {
  kind: 'clip' | 'file' | 'snippet' | 'quicklink' | 'command';
  id: string;
  title: string;
  stage: ClipStage;
  info: { label: string; value: string; icon?: Icon }[];
}
export type Detail = ClipDetail | { kind: 'chat'; id: string } | { kind: 'extension'; id: number; detail?: DetailData };

export interface MenuItem {
  title: string;
  symbol: string;
  icon: Icon | null;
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
/** The fields the highlighted row wants filled before it runs. */
export interface Strip {
  entry: string;
  icon: Icon | null;
  afterQuery: boolean;
  fields: { id: string; title: string; value: string; choice: boolean; optional: boolean; secret?: boolean }[];
  focus: string | null;
}
export interface UpdatePill {
  tone: 'progress' | 'success' | 'destructive';
  glyph: { symbol: string } | { ring: number } | 'spinner';
  title: string;
  detail: string | null;
  action: string | null;
  close: string;
}
export interface PaletteView {
  rev: number;
  mode: string;
  symbol: string;
  placeholder: string;
  query: string;
  tokens: { focus: number; reset: number; follow: number; rewrite: number; select: number };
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
  strip: Strip | null;
  header: { id: string; title: string; icon: Icon | null; help: string; open: boolean }[];
  primary: { title: string; caps: string[]; enabled: boolean; destructive: boolean } | null;
  actions: boolean;
  menu: Menu | null;
  bar: { id: string; title: string; symbol: string }[];
  barSelection: number | null;
  /** The card that is lit in the row of widgets. */
  widget?: string | null;
  update: UpdatePill | null;
  draggable: boolean;
  bodyRev: number;
  body?: Body;
  /** Absent when unchanged, null when nothing stands beside the list. */
  detail?: Detail | null;
}
export interface Look {
  dark: boolean;
  translucent: boolean;
  highContrast: boolean;
  accent: string | null;
  animations: boolean;
  scale: number;
  language: string;
}
