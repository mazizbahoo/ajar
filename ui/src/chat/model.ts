import { useSyncExternalStore } from 'react';

/** Mirrors `crates/app/src/ai/view.rs`. */
export interface Tool {
  id: string;
  label: string;
  state: 'running' | 'completed' | 'failed';
}
export type Segment =
  | { t: 'text'; text: string; arriving: boolean }
  | { t: 'search'; query: string | null; done: boolean }
  | { t: 'thought'; text: string; title: string; thinks: boolean }
  | { t: 'tools'; uses: Tool[]; running: number | null; title: string; failed: boolean };
export interface Source {
  title: string;
  host: string | null;
  url: string;
  key: string;
}
export interface Message {
  id: string;
  mine: boolean;
  /** Seconds since 1970. */
  at: number;
  state: 'streaming' | 'complete' | 'failed' | 'cancelled';
  images: number;
  documents: { name: string; symbol: string }[];
  /** What was typed, of one's own. */
  text?: string;
  segments?: Segment[];
  sources?: Source[];
  choices?: string[];
}
export type On = 'quick' | 'window' | 'history';
export interface Chat {
  session: string;
  messages: Message[];
  streaming: boolean;
  status: string | null;
  tokens: number | null;
  /** Thoughts are open until they are folded. */
  expands: boolean;
  regenerates: boolean;
  chooses: boolean;
}
interface News extends Omit<Chat, 'messages'> {
  on: On;
  ids: string[];
  changed: Message[];
}

const chats = new Map<On, Chat>();
const heard = new Set<() => void>();
/** Keeps what the core tells of a chat, also while the page that draws it is still loading. Only what moved is sent, so
 *  an unchanged message stays the same object. */
export function hear(payload: unknown) {
  const { on, ids, changed, ...rest } = payload as News;
  const known = new Map(chats.get(on)?.messages.map((m) => [m.id, m]));
  for (const m of changed) known.set(m.id, m);
  chats.set(on, { ...rest, messages: ids.flatMap((id) => known.get(id) ?? []) });
  heard.forEach((h) => h());
}
const watch = (h: () => void) => {
  heard.add(h);
  return () => void heard.delete(h);
};
export const useChat = (on: On): Chat | undefined => useSyncExternalStore(watch, () => chats.get(on));
export const timeOf = (seconds: number) => new Date(seconds * 1000).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
