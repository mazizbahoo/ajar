import type { Icon } from '../types';
import type { City, Sample } from './Widgets';

/** Mirrors `crates/app/src/settings/mod.rs`. */
export interface Option {
  value: string | number | boolean | null;
  title: string;
  icon?: Icon;
  /** The heading it stands under, first in line with those of the same. */
  section?: string | null;
  /** Drawn in place of the title, at this size. */
  text?: string;
  points?: number;
  label?: string;
  /** Set off from those before it by a line. */
  rule?: boolean;
  danger?: boolean;
  /** Ticked, where several can be. */
  on?: boolean;
}
export type Control = { id: string; off?: boolean } & (
  | { k: 'toggle'; on: boolean; small?: boolean; hint?: string; label?: string }
  | { k: 'check'; on: boolean; label: string; hint: string }
  | { k: 'pick'; value?: Option['value']; options: Option[]; title?: string; symbol?: string; prompt?: string; plain?: boolean; label?: string; many?: boolean; languages?: boolean }
  | { k: 'segments' | 'modes' | 'columns'; value: Option['value']; options: Option[] }
  | { k: 'button'; title?: string; symbol?: string; label?: string; danger?: boolean }
  | { k: 'glyph'; symbol: string; label: string; danger?: boolean }
  | { k: 'remove'; label: string }
  | { k: 'link'; text: string }
  | { k: 'text'; text: string }
  /** Words typed into the line, said with every key, or when it is left if `late`. Emptied when `epoch` moves on. */
  | { k: 'field'; value: string; prompt: string; label: string; secret: boolean; late?: boolean; mono?: boolean; short?: boolean; submits?: boolean; epoch?: number }
  /** Several lines of words. `hides` blurs what was there until it is asked for. */
  | { k: 'area'; value: string; prompt: string; label: string; hides: boolean }
  | { k: 'code'; text: string }
  /** The line itself is one of several to choose from. */
  | { k: 'choose'; on: boolean }
  /** What a search found, to add one after another. */
  | { k: 'models'; label: string; options: Option[] }
  | { k: 'icon'; value: string | null; fallback: string; options: Option[]; automatic: string; custom: string; label: string }
  | { k: 'tints'; value: string; options: Option[] }
  | { k: 'symbols'; value: string; prompt: string; none: string }
  | { k: 'mark'; symbol: string; hint: string; tone: string }
  | { k: 'status'; text: string; tone: string }
  | { k: 'stepper'; value: number; min: number; max: number; step: number }
  | { k: 'alias'; value: string; label: string }
  | { k: 'draft'; prompt: string; label: string; title: string }
  | { k: 'recorder'; action: string; caps: string[] | null; prefix: string | null; refused: boolean; link: boolean }
  | { k: 'gap' }
  | { k: 'city' }
  | { k: 'busy' }
  /** A box with a tile and a name, in a `grid` line. */
  | { k: 'tick'; on: boolean; icon: Icon; title: string; beside?: string | null }
  /** Words to click. */
  | { k: 'go'; text: string }
  /** What is typed goes out and never comes back. */
  | { k: 'name'; value: string; label: string; prompt: string }
  | { k: 'secret'; set: boolean; label: string; prompt: string; show: string; hide: string }
  /** A sentence under the line that leads elsewhere. */
  | { k: 'hint'; text: string }
);
export interface Line {
  id: string;
  title: string;
  /** Its English title, where a search result can point at it. */
  name?: string;
  kind?: 'note' | 'bar' | 'filter' | 'hero' | 'strip' | 'gallery' | 'city' | 'grid';
  /** Words that carry the line: `plain`, or `quiet` in the second colour. */
  says?: 'plain' | 'quiet';
  cards?: Sample[];
  city?: City;
  strong?: boolean;
  /** Its check box comes before everything else. */
  leads?: boolean;
  /** Dimmed, right after the title. */
  beside?: string;
  hero?: { name: string; version: string; text: string };
  subtitle?: string;
  icon?: Icon;
  lead?: boolean;
  off?: boolean;
  faint?: boolean;
  path?: boolean;
  middle?: boolean;
  top?: boolean;
  stacked?: boolean;
  wrap?: boolean;
  tone?: string;
  prompt?: string;
  value?: string;
  tall?: boolean;
  /** Blurred until it is clicked. */
  /** What is left of something, on a bar and in words. */
  meter?: { fraction: number; text: string };
  /** Work under way; without a fraction nobody knows how far. */
  progress?: { label: string; fraction?: number; share?: string; text?: string };
  redacted?: { text: string; show: string; hide: string };
  controls: Control[];
}
export interface Group {
  name: string;
  title?: string;
  footer?: string;
  off?: boolean;
  /** At the end of the title's line. */
  beside?: string;
  /** Where it stands in a panel with a list at its side. */
  place?: 'list' | 'bar' | 'head' | 'tabs';
  lines: Line[];
}
export interface Page {
  tab: string;
  groups: Group[];
}
export interface Tab {
  slug: string;
  title: string;
  symbol: string;
  tint: string;
}
export interface Way {
  tab: string;
  title: string;
  back: boolean;
  forward: boolean;
  query: string;
  results: { title: string; path: string; tab: Tab; section: string | null; name: string }[];
  sections: { title: string; tabs: Tab[] }[];
  reveal: { id: number; section: string | null; row: string | null } | null;
  words: Record<
    | 'search' | 'results' | 'back' | 'forward' | 'none' | 'hint' | 'record' | 'waiting' | 'clear' | 'copyLink' | 'alias' | 'clearAlias'
    | 'clearSearch' | 'refused',
    string
  >;
}
export interface Recording {
  action: string;
  caps: string[];
  prefix: string | null;
  label: string;
  example: boolean;
  conflict: boolean;
}
