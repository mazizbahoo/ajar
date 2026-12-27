/** What a running command draws, as `crates/extension/host` serialises it. */
export type Colour = string | { light: string; dark: string };
export interface Source {
  icon?: string;
  file?: string;
  url?: string;
  text?: string;
  of?: string;
}
export interface Picture extends Source {
  dark?: Source;
  tint?: Colour;
  mask?: string;
  fallback?: Source;
}
export interface Accessory {
  text?: string;
  /** Milliseconds since 1970. */
  date?: number;
  tag?: boolean;
  colour?: Colour;
  icon?: Picture;
  tip?: string;
}
export interface Item {
  key: number;
  title: string;
  tip?: string;
  subtitle?: string;
  icon?: Picture;
  colour?: Colour;
  accessories?: Accessory[];
}
export type Shape = { columns?: number; aspect?: string; fit?: string; inset?: string } | null;
export interface Section {
  title?: string | null;
  subtitle?: string | null;
  shape: Shape;
  items: Item[];
}
export type Fact =
  | { kind: 'separator' }
  | { kind: 'link'; title: string; text: string; target: string }
  | { kind: 'label'; title: string; text?: string; colour?: Colour; icon?: Picture }
  | { kind: 'tags'; title: string; tags: { text?: string; colour?: Colour; icon?: Picture; key?: number }[] };
export interface DetailData {
  markdown?: string;
  metadata?: Fact[];
  loading?: boolean;
}
export interface Option {
  value: string;
  title: string;
  icon?: Picture;
}
interface FieldBase {
  key: number;
  id: string;
  title?: string;
  info?: string;
  error?: string;
  placeholder?: string;
  autoFocus?: boolean;
  /** The last change of ours that it knows of. */
  seq: number;
  reset?: number;
}
export type Field =
  | { kind: 'separator' }
  | { kind: 'description'; title?: string; text: string }
  | (FieldBase &
      (
        | { kind: 'text'; value: string }
        | { kind: 'password'; value: string }
        | { kind: 'area'; value: string }
        | { kind: 'checkbox'; value: boolean; label?: string }
        | { kind: 'dropdown'; value: string; options: { title?: string; items: Option[] }[] }
        | { kind: 'tags'; value: string[]; options: { title?: string; items: Option[] }[] }
        | { kind: 'date'; value: number | null; time: boolean; min?: number; max?: number }
        | { kind: 'files'; value: string[]; files: boolean; folders: boolean; several: boolean }
      ));
export type Input = Extract<Field, FieldBase>;
export type WordKey = 'loading' | 'none' | 'failed' | 'information' | 'choose' | 'chooseFile' | 'chooseFolder' | 'remove' | 'clear' | 'copy';
export interface Drawn {
  words: Record<WordKey, string>;
  kind: 'blank' | 'failed' | 'list' | 'grid' | 'detail' | 'form' | 'menu-bar';
  screen: number;
  loading?: boolean;
  title?: string | null;
  sections?: Section[];
  empty?: { title?: string; text?: string; icon?: Picture };
  showsDetail?: boolean;
  detail?: DetailData;
  fields?: Field[];
  link?: { text: string; target: string };
  focus?: [number | null, number];
  message?: string;
  stack?: string;
}
