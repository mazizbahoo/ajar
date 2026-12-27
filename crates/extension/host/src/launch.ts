// What the app hands over before the extension's code is loaded, for much of the API answers at once.
export type LaunchType = 'userInitiated' | 'background';
export interface Launch {
  /** The command's built file. */
  file: string;
  mode: 'view' | 'no-view' | 'menu-bar';
  name: string;
  extension: string;
  title: string;
  owner: string;
  assets: string;
  support: string;
  cache: string;
  version: string;
  dark: boolean;
  large: boolean;
  development: boolean;
  type: LaunchType;
  preferences: Record<string, unknown>;
  arguments: Record<string, string>;
  context?: Record<string, unknown>;
  fallbackText?: string;
  draft?: Record<string, unknown>;
  /** Values of fields and dropdowns that asked to be kept. */
  stored?: Record<string, unknown>;
  /** The item of a menu that someone clicked: its place, and its title in case the menu changed. */
  choice?: { path: number[]; title: string; secondary?: boolean };
}
export let launch: Launch;
export const begin = (l: Launch) => void (launch = l);
