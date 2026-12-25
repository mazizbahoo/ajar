/** The one door to the core. The app, the browser preview and the website each stand behind it. */
export interface Bridge {
  invoke<T = unknown>(command: string, args?: unknown): Promise<T>;
  /** Every event sent to this window, in the order the core sent them. */
  listen(handler: (event: string, payload: unknown) => void): () => void;
  iconUrl(key: string, pixels: number): string;
  /** Moves the window with the pointer, where there is a window. */
  startDrag?(): void;
  /** An overlay's own size, so its glass fits; -1 when it starts to leave and 0 once it has gone. */
  overlay?(width: number, height: number): void;
}

const params = new URLSearchParams(location.search);
export const view = params.get('view') ?? 'palette';
export const isTauri = '__TAURI_INTERNALS__' in window;

function devBridge(): Bridge {
  return {
    async invoke<T>(command: string, args: unknown = {}) {
      const answer = await fetch(`/invoke/${view}/${command}`, { method: 'POST', body: JSON.stringify(args) });
      const { ok, error } = (await answer.json()) as { ok: T; error?: string };
      if (error) throw new Error(error);
      return ok;
    },
    listen(handler) {
      const source = new EventSource(`/events/${view}`);
      source.onmessage = (m) => {
        const { event, payload } = JSON.parse(m.data as string) as { event: string; payload: unknown };
        handler(event, payload);
      };
      return () => source.close();
    },
    iconUrl: (key, pixels) => `/icon/${pixels}/${encodeURIComponent(key)}`,
  };
}

async function tauriBridge(): Promise<Bridge> {
  const { invoke, convertFileSrc, Channel } = await import('@tauri-apps/api/core');
  // The core knows one channel per window, so every listener here shares it.
  const handlers = new Set<(event: string, payload: unknown) => void>();
  let channel: InstanceType<typeof Channel<{ event: string; payload: unknown }>> | undefined;
  return {
    invoke: (command, args = {}) => invoke('call', { command, args }),
    listen(handler) {
      handlers.add(handler);
      if (!channel) {
        channel = new Channel();
        channel.onmessage = ({ event, payload }) => handlers.forEach((h) => h(event, payload));
        void invoke('subscribe', { channel });
      }
      return () => void handlers.delete(handler);
    },
    // Encoded whole by Tauri, so the key goes in as it is.
    iconUrl: (key, pixels) => convertFileSrc(`${pixels}/${key}`, 'icon'),
    startDrag: () => void invoke('start_drag'),
    overlay: (width, height) => void invoke('overlay', { width, height }),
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
