import type { Icon } from '../types';

export interface GraphLine {
  color: string;
  /** Stretches without a gap, each point from 0 to 1 both ways. */
  runs: [number, number][][];
}
export interface HourView {
  time: string | null;
  symbol: string;
  temperature: string;
}
export interface UsageView {
  id: string;
  icon: Icon;
  title: string;
  percent: string;
  used: string;
  fraction: number;
  level: 'normal' | 'high' | 'critical';
  /** The reading may be out of date. */
  old: boolean;
  help: string;
}
/** Mirrors `crates/app/src/widgets.rs`. */
export type Content =
  | { k: 'status'; title: string; detail: string; icon: Icon | 'play' | null }
  | {
      k: 'weather';
      city: string;
      failed: boolean;
      first: HourView;
      sunny: boolean;
      hours: HourView[];
      help: string;
    }
  | {
      k: 'clocks';
      rows: {
        id: string;
        name: string;
        time: string;
        day: string | null;
        help: string;
      }[];
    }
  | {
      k: 'recent';
      act: 'note' | 'chat';
      symbol: string;
      rows: {
        id: string;
        title: string;
        at: number;
        /** Another symbol, and what it means. */ says?: [string, string] | null;
      }[];
      dated: boolean;
    }
  | { k: 'agenda'; rows: { id: string; title: string; color: string | null; at: string; pill: string | null; soon: boolean }[]; narrow: boolean }
  | { k: 'usage'; rows: UsageView[]; listed: boolean }
  | {
      k: 'player';
      title: string;
      artist: string;
      playing: boolean;
      toggle: boolean;
      previous: boolean;
      next: boolean;
      words: { toggle: string; previous: string; next: string };
      duration: number;
      position: number;
      observed: number;
      rate: number;
      art: string | null;
      icon: Icon;
      span: number;
    }
  | {
      k: 'graph';
      of: 'network';
      wide: boolean;
      down: [string, string];
      up: [string, string];
      lines: GraphLine[];
    }
  | {
      k: 'graph';
      of: 'cpu' | 'memory';
      symbol: string;
      label: string;
      texts: [string, string][];
      lines: GraphLine[];
    }
  /** The two that only stand for a card on the settings page. */
  | { k: 'example'; icon: Icon; title: string; detail: string }
  | { k: 'mini'; icon: Icon; title: string };
export interface WidgetCard {
  kind: string;
  span: number;
  title: string;
  /** What Enter does. */
  primary: string;
  pages: number;
  page: number;
  words: [string, string];
  content: Content;
}
