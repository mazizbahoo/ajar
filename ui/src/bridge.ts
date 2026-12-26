/** An overlay's own shape, so its glass fits. A width of -1 starts its exit and 0 ends it. */
export interface Overlay {
  width: number;
  height: number;
  radius?: number;
  /** Higher on the screen, where the volume shows. */
  raised?: boolean;
  /** Takes clicks, which overlays otherwise let through. */
  interactive?: boolean;
  /** How long its exit takes, where that differs. */
  seconds?: number;
}

/** The one door to the core. The app, the browser preview and the website each stand behind it. */
export interface Bridge {
  invoke<T = unknown>(command: string, args?: unknown): Promise<T>;
  /** Every event sent to this window, in the order the core sent them. */
  listen(handler: (event: string, payload: unknown) => void): () => void;
  iconUrl(key: string, pixels: number): string;
  /** The film or sound behind a clipboard entry. */
  mediaUrl(id: string): string;
  /** Moves the window with the pointer, where there is a window. */
  startDrag?(): void;
  overlay?(size: Overlay): void;
}

const params = new URLSearchParams(location.search);
export const view = params.get('view') ?? 'palette';
export const isTauri = '__TAURI_INTERNALS__' in window;

function devBridge(): Bridge {
  let listening: Promise<unknown> = Promise.resolve();
  return {
    async invoke<T>(command: string, args: unknown = {}) {
      // An intent sent before the stream opens would have its answer lost.
      await listening;
      const answer = await fetch(`/invoke/${view}/${command}`, { method: 'POST', body: JSON.stringify(args) });
      const { ok, error } = (await answer.json()) as { ok: T; error?: string };
      if (error) throw new Error(error);
      return ok;
    },
    listen(handler) {
      const source = new EventSource(`/events/${view}`);
      listening = new Promise((open) => (source.onopen = open));
      source.onmessage = (m) => {
        const { event, payload } = JSON.parse(m.data as string) as { event: string; payload: unknown };
        handler(event, payload);
      };
      return () => source.close();
    },
    iconUrl: (key, pixels) => `/icon/${pixels}/${encodeURIComponent(key)}`,
    mediaUrl: (id) => `/media/${id}`,
  };
}

async function tauriBridge(): Promise<Bridge> {
  const { invoke, convertFileSrc, Channel } = await import('@tauri-apps/api/core');
  // The core knows one channel per window, so every listener here shares it.
  const handlers = new Set<(event: string, payload: unknown) => void>();
  // What a window is opened for arrives before its view has loaded, when only the look is listened for.
  const early: { event: string; payload: unknown }[] = [];
  let channel: InstanceType<typeof Channel<{ event: string; payload: unknown }>> | undefined;
  return {
    invoke: (command, args = {}) => invoke('call', { command, args }),
    listen(handler) {
      handlers.add(handler);
      if (!channel) {
        channel = new Channel();
        channel.onmessage = (message) => {
          if (handlers.size < 2 && message.event !== 'look') early.push(message);
          else handlers.forEach((h) => h(message.event, message.payload));
        };
        void invoke('subscribe', { channel });
      }
      if (handlers.size > 1) early.splice(0).forEach(({ event, payload }) => handler(event, payload));
      return () => void handlers.delete(handler);
    },
    // Encoded whole by Tauri, so the key goes in as it is.
    iconUrl: (key, pixels) => convertFileSrc(`${pixels}/${key}`, 'icon'),
    mediaUrl: (id) => convertFileSrc(id, 'media'),
    startDrag: () => void invoke('start_drag'),
    overlay: (size) => void invoke('overlay', { size }),
  };
}

export let bridge: Bridge;
export async function connect(custom?: Bridge) {
  bridge = custom ?? (isTauri ? await tauriBridge() : devBridge());
}
let queue: Promise<unknown> = Promise.resolve();
/** Sends an intent. Each waits for the one before, so fast typing can never arrive shuffled. */
export function send(command: string, args?: unknown): Promise<unknown> {
  queue = queue.then(() => bridge.invoke(command, args)).catch(console.error);
  return queue;
}
