// Everything that isn't drawing: what `@raycast/api` offers as functions, most of it asked of the app.
import { createHash, randomBytes, randomUUID } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { flushed, call, tell } from './wire';
import { launch } from './launch';
import { image } from './image';
import { keysOf } from './shortcut';

export type PathLike = string | Buffer | URL;
export const pathOf = (p: PathLike) => (p instanceof URL ? fileURLToPath(p) : String(p));
const NAME = 'Ajar';

/** Functions the app calls back, by a number of ours: a toast's buttons outlive the call that showed it. */
const callbacks = new Map<number, () => unknown>();
let lastCallback = 0;
export const keep = (run: () => unknown) => {
  callbacks.set(++lastCallback, run);
  return lastCallback;
};
export const callback = (id: number) => callbacks.get(id)?.();

// ---- Clipboard

type Content = string | number | { text?: string; html?: string; file?: PathLike };
export const contentOf = (c: Content) =>
  typeof c === 'object' && c !== null
    ? { text: c.text, html: c.html, file: c.file === undefined ? undefined : pathOf(c.file) }
    : { text: String(c) };
export const Clipboard = {
  copy: (content: Content, options?: { transient?: boolean; concealed?: boolean }) =>
    call('clipboard.copy', { ...contentOf(content), concealed: !!(options?.concealed || options?.transient) }),
  paste: (content: Content, options?: { closeMainWindow?: boolean }) =>
    call('clipboard.paste', { ...contentOf(content), keepOpen: options?.closeMainWindow === false }),
  clear: () => call('clipboard.clear'),
  read: (options?: { offset?: number }) =>
    call<{ text: string; file?: string; html?: string }>('clipboard.read', { offset: options?.offset ?? 0 }),
  readText: async (options?: { offset?: number }) => (await Clipboard.read(options)).text || undefined,
};

// ---- Storage

type Value = string | number | boolean;
export const LocalStorage = {
  allItems: () => call<Record<string, Value>>('storage.all'),
  getItem: (key: string) => call<Value | undefined>('storage.get', { key }),
  setItem: (key: string, value: Value) => call('storage.set', { key, value }),
  removeItem: (key: string) => call('storage.remove', { key }),
  clear: () => call('storage.clear'),
};

/** Answers at once and across runs, so it lives in files of the extension's own folder. */
export class Cache {
  static get STORAGE_DIRECTORY_NAME() {
    return 'com.raycast.api.cache';
  }
  static get DEFAULT_CAPACITY() {
    return 10 * 1024 * 1024;
  }
  #folder: string;
  #capacity: number;
  #known = new Map<string, string>();
  #heard = new Set<(key: string | undefined, data: string | undefined) => void>();
  constructor(options?: { namespace?: string; directory?: string; capacity?: number }) {
    this.#folder = options?.directory ?? launch.cache;
    if (options?.namespace) this.#folder = join(this.#folder, createHash('sha1').update(options.namespace).digest('hex'));
    this.#capacity = options?.capacity ?? Cache.DEFAULT_CAPACITY;
    // Handed around on their own, as `useSyncExternalStore(cache.subscribe, …)` does.
    for (const name of ['get', 'has', 'set', 'remove', 'clear', 'subscribe'] as const) (this as any)[name] = (this[name] as any).bind(this);
  }
  get storageDirectory() {
    return this.#folder;
  }
  #file(key: string) {
    return join(this.#folder, `${createHash('sha256').update(key).digest('hex')}.json`);
  }
  #files() {
    if (!existsSync(this.#folder)) return [];
    return readdirSync(this.#folder)
      .filter((n) => n.endsWith('.json'))
      .map((n) => join(this.#folder, n));
  }
  get(key: string) {
    if (this.#known.has(key)) return this.#known.get(key);
    try {
      const data = readFileSync(this.#file(key), 'utf8');
      this.#known.set(key, data);
      return data;
    } catch {
      return undefined;
    }
  }
  has(key: string) {
    return this.#known.has(key) || existsSync(this.#file(key));
  }
  get isEmpty() {
    return !this.#files().length;
  }
  set(key: string, data: string) {
    this.#known.set(key, data);
    mkdirSync(this.#folder, { recursive: true });
    const file = this.#file(key);
    // Whole or not at all: another command of the extension may read it meanwhile.
    writeFileSync(`${file}.${process.pid}`, data);
    renameSync(`${file}.${process.pid}`, file);
    this.#trim(file);
    this.#tell(key, data);
  }
  /** The longest unused go first once it is over its size. */
  #trim(kept: string) {
    const all = this.#files().map((path) => ({ path, stat: statSync(path, { throwIfNoEntry: false }) }));
    let size = all.reduce((sum, f) => sum + (f.stat?.size ?? 0), 0);
    if (size <= this.#capacity) return;
    all.sort((a, b) => (a.stat?.mtimeMs ?? 0) - (b.stat?.mtimeMs ?? 0));
    for (const f of all) {
      if (size <= this.#capacity) break;
      if (f.path === kept) continue;
      rmSync(f.path, { force: true });
      size -= f.stat?.size ?? 0;
    }
    this.#known.clear();
  }
  remove(key: string) {
    const had = this.has(key);
    this.#known.delete(key);
    rmSync(this.#file(key), { force: true });
    if (had) this.#tell(key, undefined);
    return had;
  }
  clear(options = { notifySubscribers: true }) {
    this.#known.clear();
    this.#files().forEach((f) => rmSync(f, { force: true }));
    if (options.notifySubscribers) this.#tell(undefined, undefined);
  }
  subscribe(heard: (key: string | undefined, data: string | undefined) => void) {
    this.#heard.add(heard);
    return () => void this.#heard.delete(heard);
  }
  #tell(key: string | undefined, data: string | undefined) {
    this.#heard.forEach((h) => h(key, data));
  }
}

// ---- Windows and messages

export enum PopToRootType {
  Default = 'default',
  Immediate = 'immediate',
  Suspended = 'suspended',
}
interface Leaving {
  clearRootSearch?: boolean;
  popToRootType?: PopToRootType;
}
export const closeMainWindow = (o?: Leaving) =>
  call('window.close', { clear: !!o?.clearRootSearch, pop: o?.popToRootType ?? 'default' });
export const popToRoot = (o?: { clearSearchBar?: boolean }) => call('window.root', { clear: !!o?.clearSearchBar });
interface HudAction {
  title: string;
  onAction: () => void;
}
const hudAction = (a?: HudAction) => a && { title: a.title, callback: keep(a.onAction) };
export const showHUD = (title: string, o?: Leaving & { primaryAction?: HudAction; secondaryAction?: HudAction }) =>
  call('hud', {
    title: String(title),
    clear: !!o?.clearRootSearch,
    pop: o?.popToRootType ?? 'default',
    actions: [hudAction(o?.primaryAction), hudAction(o?.secondaryAction)].filter(Boolean),
  });

enum ToastStyle {
  Success = 'SUCCESS',
  Failure = 'FAILURE',
  Animated = 'ANIMATED',
}
interface ToastAction {
  title: string;
  shortcut?: unknown;
  onAction: (toast: Toast) => void;
}
interface ToastOptions {
  title: string;
  message?: string;
  style?: ToastStyle;
  primaryAction?: ToastAction;
  secondaryAction?: ToastAction;
}
let lastToast = 0;
export class Toast {
  static Style = ToastStyle;
  #id = ++lastToast;
  #shown = false;
  #queued = false;
  #is: ToastOptions;
  constructor(options: ToastOptions) {
    this.#is = { ...options };
  }
  #set<K extends keyof ToastOptions>(key: K, value: ToastOptions[K]) {
    this.#is[key] = value;
    // Several changes in a row are one message.
    if (!this.#shown || this.#queued) return;
    this.#queued = true;
    queueMicrotask(() => {
      this.#queued = false;
      if (this.#shown) void this.#send();
    });
  }
  #send() {
    const act = (a?: ToastAction) => a && { title: a.title, shortcut: keysOf(a.shortcut), callback: keep(() => a.onAction(this)) };
    const { title, message, style, primaryAction, secondaryAction } = this.#is;
    return call('toast', {
      id: this.#id,
      title: String(title ?? ''),
      message: message === undefined || message === null ? undefined : String(message),
      style: (style ?? ToastStyle.Success).toLowerCase(),
      actions: [act(primaryAction), act(secondaryAction)].filter(Boolean),
    });
  }
  get title() {
    return this.#is.title;
  }
  set title(v) {
    this.#set('title', v);
  }
  get message() {
    return this.#is.message;
  }
  set message(v) {
    this.#set('message', v);
  }
  get style() {
    return this.#is.style ?? ToastStyle.Success;
  }
  set style(v) {
    this.#set('style', v);
  }
  get primaryAction() {
    return this.#is.primaryAction;
  }
  set primaryAction(v) {
    this.#set('primaryAction', v);
  }
  get secondaryAction() {
    return this.#is.secondaryAction;
  }
  set secondaryAction(v) {
    this.#set('secondaryAction', v);
  }
  async show() {
    this.#shown = true;
    await this.#send();
  }
  async hide() {
    this.#shown = false;
    await call('toast.hide', { id: this.#id });
  }
}
export async function showToast(options: ToastOptions | ToastStyle, title?: string, message?: string) {
  const toast = new Toast(typeof options === 'string' ? { style: options, title: title ?? '', message } : options);
  await toast.show();
  return toast;
}

enum AlertActionStyle {
  Default = 'default',
  Cancel = 'cancel',
  Destructive = 'destructive',
}
export const Alert = { ActionStyle: AlertActionStyle };
interface AlertAction {
  title: string;
  style?: AlertActionStyle;
  onAction?: () => void;
}
export async function confirmAlert(o: {
  title: string;
  message?: string;
  icon?: unknown;
  primaryAction?: AlertAction;
  dismissAction?: AlertAction;
  rememberUserChoice?: boolean;
}) {
  const button = (a?: AlertAction) => a && { title: a.title, style: a.style ?? 'default' };
  const yes = await call<boolean>('alert', {
    title: o.title,
    message: o.message,
    icon: image(o.icon),
    primary: button(o.primaryAction),
    dismiss: button(o.dismissAction),
    remember: !!o.rememberUserChoice,
  });
  (yes ? o.primaryAction : o.dismissAction)?.onAction?.();
  return yes;
}

// ---- The system

export interface Application {
  name: string;
  localizedName?: string;
  path: string;
  bundleId?: string;
  windowsAppId?: string;
}
export const appOf = (a?: Application | string) => (typeof a === 'object' ? a.path : a);
export const open = (target: string, application?: Application | string) =>
  call('open', { target: String(target), application: appOf(application) });
export const showInFinder = (path: PathLike) => call('reveal', { path: pathOf(path) });
export const trash = (path: PathLike | PathLike[]) => call('trash', { paths: [path].flat().map((p) => pathOf(p as PathLike)) });
export const getApplications = (path?: PathLike) =>
  call<Application[]>('applications', { path: path === undefined ? undefined : pathOf(path) });
export const getDefaultApplication = (path: PathLike) => call<Application>('application.default', { path: pathOf(path) });
export const getFrontmostApplication = () => call<Application>('application.front');
export const getSelectedText = () => call<string>('selection.text');
export const getSelectedFinderItems = () => call<{ path: string }[]>('selection.files');
export const openExtensionPreferences = () => call('preferences.open', {});
export const openCommandPreferences = () => call('preferences.open', { command: launch.name });
export const updateCommandMetadata = (o: { subtitle?: string | null }) =>
  call('command.subtitle', { subtitle: o.subtitle ?? null });
export const launchCommand = (o: Record<string, any>) =>
  call('command.launch', {
    owner: o.ownerOrAuthorName,
    extension: o.extensionName,
    name: o.name,
    background: o.type === 'background',
    arguments: o.arguments ?? {},
    context: o.context ?? undefined,
    fallbackText: o.fallbackText ?? undefined,
  });
export const create = (kind: 'snippet' | 'quicklink' | 'mcp', values: unknown) => call('create', { kind, values });
export const quickLook = (path: PathLike, name?: string) => call('quicklook', { path: pathOf(path), name: name ?? undefined });

export const getPreferenceValues = () => ({ ...launch.preferences });
export const captureException = (e: unknown) =>
  tell('log', { level: 'error', text: e instanceof Error ? (e.stack ?? e.message) : String(e) });
export const captureMemorySnapshot = () => {};
export const randomId = () => randomUUID();

// ---- What only Raycast's own servers or its browser add-on can answer

const unavailable = (what: string) => new Error(`${what} is a Raycast service, which ${NAME} doesn't have.`);
const refuses = (what: string) => async () => {
  throw unavailable(what);
};
/** Any model an extension names, so that reading one doesn't fail before it is used. */
const models = new Proxy({} as Record<string, string>, { get: (_, name) => (typeof name === 'string' ? name : undefined) });
export const AI = {
  ask: (..._: unknown[]) => Object.assign(refuses('Raycast AI')(), { on: () => {} }),
  refreshModels: refuses('Raycast AI'),
  experimental_decide: refuses('Raycast AI'),
  Model: models,
  Creativity: { None: 'none', Low: 'low', Medium: 'medium', High: 'high', Maximum: 'maximum' },
};
export const BrowserExtension = {
  getContent: refuses("Raycast's browser extension"),
  getTabs: refuses("Raycast's browser extension"),
};
export const WindowManagement = new Proxy(
  { DesktopType: { User: 'user', FullScreen: 'fullscreen' } } as Record<string, unknown>,
  { get: (known, name) => (typeof name === 'string' ? (known[name] ?? refuses("Raycast's window management")) : undefined) },
);
const refused = new Set<unknown>([AI, BrowserExtension, WindowManagement]);
export const canAccess = (api: unknown) => !refused.has(api);

// ---- Signing in

enum RedirectMethod {
  Web = 'web',
  App = 'app',
  AppURI = 'appURI',
  ClientIdMetadataDocument = 'clientIdMetadataDocument',
}
const REDIRECTS: Record<RedirectMethod, string> = {
  web: 'https://raycast.com/redirect?packageName=Extension',
  app: 'raycast://oauth?package_name=Extension',
  appURI: 'com.raycast:/oauth?package_name=Extension',
  clientIdMetadataDocument: 'https://raycast.com/redirect?packageName=Extension',
};
const DOCUMENT = 'https://www.raycast.com/.well-known/oauth-client-metadata/raycast.json';
interface Tokens {
  accessToken: string;
  refreshToken?: string;
  idToken?: string;
  expiresIn?: number;
  scope?: string;
  updatedAt: Date;
}
class TokenSet {
  accessToken!: string;
  refreshToken?: string;
  idToken?: string;
  expiresIn?: number;
  scope?: string;
  updatedAt!: Date;
  constructor(t: Tokens) {
    Object.assign(this, t);
  }
  isExpired() {
    // A little early, so a token never runs out on its way.
    return this.expiresIn !== undefined && Date.now() > this.updatedAt.getTime() + this.expiresIn * 1000 - 30000;
  }
}
const url64 = (b: Buffer) => b.toString('base64url');
interface Request {
  clientId: string;
  codeChallenge: string;
  codeVerifier: string;
  state: string;
  redirectURI: string;
  toURL(): string;
}
class PKCEClient {
  redirectMethod: RedirectMethod;
  providerName: string;
  providerIcon?: unknown;
  providerId: string;
  description?: string;
  revocationEndpoint?: string;
  constructor(o: {
    redirectMethod: RedirectMethod;
    providerName: string;
    providerIcon?: unknown;
    providerId?: string;
    description?: string;
    revocationEndpoint?: string;
  }) {
    this.redirectMethod = o.redirectMethod;
    this.providerName = o.providerName;
    this.providerIcon = o.providerIcon;
    this.providerId = o.providerId ?? o.providerName.toLowerCase().replace(/[^a-z0-9]+/g, '-');
    this.description = o.description;
    this.revocationEndpoint = o.revocationEndpoint;
  }
  async authorizationRequest(o: { endpoint: string; clientId?: string; scope: string; extraParameters?: Record<string, string> }) {
    const codeVerifier = url64(randomBytes(32));
    const codeChallenge = url64(createHash('sha256').update(codeVerifier).digest());
    // Raycast's web page passes the answer on to the app by what the state says.
    const flavor = 'release';
    const state = url64(Buffer.from(JSON.stringify({ id: randomUUID(), flavor, providerName: this.providerName })));
    const clientId = o.clientId ?? DOCUMENT;
    const redirectURI = REDIRECTS[this.redirectMethod] ?? REDIRECTS.web;
    const request: Request = {
      clientId,
      codeChallenge,
      codeVerifier,
      state,
      redirectURI,
      toURL() {
        const url = new URL(o.endpoint);
        const all = {
          client_id: clientId,
          code_challenge: codeChallenge,
          code_challenge_method: 'S256',
          redirect_uri: redirectURI,
          response_type: 'code',
          scope: o.scope,
          state,
          ...o.extraParameters,
        };
        Object.entries(all).forEach(([k, v]) => v !== undefined && url.searchParams.set(k, v));
        return url.toString();
      },
    };
    return request;
  }
  async authorize(o: Request | { url: string }) {
    const url = 'url' in o ? o.url : o.toURL();
    const code = await call<string>('oauth.authorize', {
      url,
      state: new URL(url).searchParams.get('state') ?? '',
      provider: this.providerName,
      icon: image(this.providerIcon),
      description: this.description,
    });
    return { authorizationCode: code };
  }
  async setTokens(o: Record<string, any>) {
    const scope = o.scope;
    const tokens = {
      accessToken: o.accessToken ?? o.access_token,
      refreshToken: o.refreshToken ?? o.refresh_token,
      idToken: o.idToken ?? o.id_token,
      expiresIn: o.expiresIn ?? o.expires_in,
      scope: Array.isArray(scope) ? scope.join(' ') : scope,
      updatedAt: new Date().toISOString(),
    };
    await call('oauth.set', { provider: this.providerId, tokens: JSON.stringify(tokens) });
  }
  async getTokens() {
    const kept = await call<string | undefined>('oauth.get', { provider: this.providerId });
    if (!kept) return undefined;
    const t = JSON.parse(kept);
    return new TokenSet({ ...t, updatedAt: new Date(t.updatedAt) });
  }
  removeTokens() {
    return call('oauth.remove', { provider: this.providerId });
  }
}
export const OAuth = { PKCEClient, RedirectMethod, TokenSet, clientIdMetadataDocument: DOCUMENT };

/** Ends the run once everything said is on its way. */
export async function finish(how: Record<string, unknown> = {}) {
  tell('done', how);
  await flushed();
}
