// Runs one command of one extension. The app starts it, says what to run, and hears back what to draw.
import { readFileSync } from 'node:fs';
import Module from 'node:module';
import { dirname } from 'node:path';
import * as React from 'react';
import * as jsx from 'react/jsx-runtime';
import { api, useRendered } from './api';
import { begin, launch, type Launch } from './launch';
import { callback, finish } from './calls';
import { onChanged } from './components';
import { back, Guard, Stack } from './navigation';
import { find, render, spoil, urgent, type Node, type Root } from './reconciler';
import { mainOf, menuAt, resend, screen, valueOf, valuesOf } from './serialize';
import { listen, takeOutput, tell, tellRaw } from './wire';
import { onlyOnMacs, watchPrograms } from './programs';

const own: Record<string, unknown> = {
  react: React,
  'react/jsx-runtime': jsx,
  // Extensions built for development ask for this one. It takes the same arguments first.
  'react/jsx-dev-runtime': { ...jsx, jsxDEV: (jsx as any).jsx },
  '@raycast/api': api,
};
const loader = Module as any;
const load = loader._load;
loader._load = (name: string, ...rest: unknown[]) => own[name] ?? foreign(name) ?? load(name, ...rest);
/** A built command is always in the older module format, whatever the extension's package.json says of its sources. */
function commandOf(file: string) {
  const module = new loader(file, null);
  module.filename = file;
  module.paths = loader._nodeModulePaths(dirname(file));
  module._compile(readFileSync(file, 'utf8').replace(/^\uFEFF/, ''), file, 'commonjs');
  return module.exports;
}
/** A part in Swift or Rust that the build left out. The rest of the extension works; only using it fails. */
function foreign(name: string) {
  const language = /^(swift|rust):/.exec(name)?.[1];
  if (!language) return undefined;
  const missing = async () => {
    throw new Error(language === 'swift' ? 'This part is written in Swift and only runs on macOS.' : "This part is written in Rust and wasn't built. Install the extension from the store instead.");
  };
  return new Proxy({ __esModule: true } as Record<string, unknown>, { get: (o, k) => (k in o || typeof k === 'symbol' || k === 'then' ? o[k as string] : missing) });
}

const root: Root = { children: [], changed: () => draw() };
let isWaiting = false;
let isOver = false;
let hasDrawn = false;
let hasTyped = false;
const top = () => root.children.filter((c) => c.type === 'screen').at(-1);
function draw() {
  if (isWaiting) return;
  isWaiting = true;
  // Several steps in a row are drawn as one.
  setImmediate(() => {
    isWaiting = false;
    const shown = top();
    if (!shown || isOver) return;
    hasDrawn = true;
    if (launch.mode === 'menu-bar') return settle(shown);
    tellRaw('screen', screen(shown, root.children.filter((c) => c.type === 'screen').length - 1));
    const main = mainOf(shown);
    if (hasTyped && main?.type === 'form' && main.props.enableDrafts) tell('draft', { values: valuesOf(main, true) });
    hasTyped = false;
  });
}
const said = (e: unknown) =>
  e instanceof Error ? { message: onlyOnMacs(e.message) ?? (e.message || e.name), stack: e.stack } : { message: String(e), stack: undefined };
function failed(e: unknown) {
  if (isOver) return;
  isOver = true;
  tell('failed', said(e));
}

/** A menu is done once it stops loading. A chosen item runs then, for the menu that was shown is long gone. */
let hasChosen = false;
function settle(shown: Node) {
  const main = mainOf(shown);
  tellRaw('screen', screen(shown, 0));
  if (main?.props.isLoading || hasChosen) return;
  if (!launch.choice) return void finish();
  hasChosen = true;
  const chosen = main && menuAt(main, launch.choice.path);
  if (!chosen || chosen.props.title !== launch.choice.title) return void finish({ missed: true });
  void run(() => chosen.props.onAction?.({ type: launch.choice!.secondary ? 'right-click' : 'left-click' })).then(() => finish());
}

/** A handler that fails says so in a toast, and the command goes on. */
async function run(work: () => unknown) {
  try {
    await urgent(work);
  } catch (e) {
    tell('problem', said(e));
  }
}
const names = new Set(['run', 'onOpen', 'onAction', 'onSearchTextChange', 'onSelectionChange', 'onLoadMore', 'onFocus', 'onBlur']);
function hear(method: string, p: any) {
  const n: Node | undefined = p?.node === undefined ? undefined : find(p.node);
  if (method === 'start') return void start(p);
  if (method === 'back') return void run(back);
  if (method === 'callback') return void run(() => callback(p.id));
  if (method === 'resend') return resend(), draw();
  // It went while the message was on its way.
  if (!n) return;
  if (method === 'change') return change(n, p);
  if (method !== 'event' || !names.has(p.prop)) return;
  if (p.prop === 'run') return void run(() => n.props.run?.(n));
  if (p.prop === 'onLoadMore') return void run(() => n.props.pagination?.onLoadMore?.());
  if (p.prop === 'onSearchTextChange') n.seq = p.seq;
  if (p.prop === 'onFocus' || p.prop === 'onBlur') {
    const type = p.prop === 'onFocus' ? 'focus' : 'blur';
    return void run(() => n.props[p.prop]?.({ type, target: { id: n.props.id, value: valueOf(n) } }));
  }
  void run(() => n.props[p.prop]?.(...(p.args ?? [])));
}
/** Of a field or of the dropdown in the search bar. */
function change(n: Node, p: { value: unknown; seq?: number }) {
  const value = n.props.kind === 'date' && typeof p.value === 'number' ? new Date(p.value) : p.value;
  n.held = { value };
  if (p.seq !== undefined) n.seq = p.seq;
  spoil(n);
  if (n.type === 'dropdown' && n.props.storeValue) tell('store', { key: `dropdown ${n.props.id ?? ''}`, value });
  void run(() => n.props.onChange?.(value));
  hasTyped = true;
  draw();
}

function start(l: Launch) {
  begin(l);
  Object.assign(process.env, { NODE_ENV: l.development ? 'development' : 'production' });
  // Some look for files next to where they run, as they do in Raycast.
  try {
    process.chdir(l.support);
  } catch {
    // It stays where it is.
  }
  const props = {
    launchType: l.type,
    arguments: l.arguments,
    draftValues: l.draft,
    launchContext: l.context,
    fallbackText: l.fallbackText,
  };
  try {
    const module = commandOf(l.file);
    const command = module?.default ?? module;
    if (typeof command !== 'function' && !useRendered.element) throw new Error('This command has nothing to run.');
    if (l.mode === 'no-view') {
      // Done when it says so, and not when its timers run out.
      return void Promise.resolve(command(props)).then(() => finish(), failed);
    }
    const ui = useRendered.element ?? React.createElement(command, props);
    const left = () => tell('left');
    render(React.createElement(Guard, { failed, children: React.createElement(Stack, { left, children: ui }) }), root, failed);
  } catch (e) {
    failed(e);
  }
}

takeOutput();
watchPrograms();
onChanged(draw);
process.on('uncaughtException', (e) => (hasDrawn ? tell('problem', said(e)) : failed(e)));
process.on('unhandledRejection', (e) => (hasDrawn ? tell('problem', said(e)) : failed(e)));
listen(hear);
tell('ready', { node: process.version });
