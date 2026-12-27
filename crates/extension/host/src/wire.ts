// One JSON object per line, both ways. The extension's own output must never get in between.
import { createInterface } from 'node:readline';

type Json = unknown;
interface Incoming {
  id?: number;
  method?: string;
  params?: Json;
  result?: Json;
  error?: string;
}

const print = process.stdout.write.bind(process.stdout);
/** On a line of its own, whatever something else may have printed before it. */
const write = (line: string, done?: () => void) => print(`\n${line}`, done);
const waiting = new Map<number, { yes: (v: any) => void; no: (e: Error) => void }>();
let last = 0;

export const tell = (method: string, params: Json = {}) => void write(`${JSON.stringify({ method, params })}\n`);
/** For what is JSON already. */
export const tellRaw = (method: string, json: string) => void write(`{"method":"${method}","params":${json}}\n`);
/** Asks the app for something only it can do. */
export function call<T = void>(method: string, params: Json = {}): Promise<T> {
  // Taken here, for the stack to name the line of the extension that asked.
  const at = new Error();
  return new Promise((yes, no) => {
    const id = ++last;
    waiting.set(id, {
      yes,
      no: (e) => {
        at.message = e.message;
        no(at);
      },
    });
    write(`${JSON.stringify({ id, method, params })}\n`);
  });
}

export function listen(hear: (method: string, params: any) => void) {
  const lines = createInterface({ input: process.stdin, crlfDelay: Infinity });
  lines.on('line', (line) => {
    if (!line) return;
    const m = JSON.parse(line) as Incoming;
    if (m.method) return hear(m.method, m.params);
    const asked = waiting.get(m.id!);
    waiting.delete(m.id!);
    if (m.error !== undefined) asked?.no(new Error(m.error));
    else asked?.yes(m.result ?? undefined);
  });
  // The app went, however it went.
  lines.on('close', () => process.exit(0));
}

/** What the extension prints goes to the app as lines of its log. */
export function takeOutput() {
  const redirect = (level: string) =>
    ((chunk: string | Uint8Array, encoding?: unknown, done?: unknown) => {
      const text = typeof chunk === 'string' ? chunk : Buffer.from(chunk).toString('utf8');
      if (text.trim()) tell('log', { level, text: text.replace(/\n$/, '').slice(0, 20000) });
      const then = typeof encoding === 'function' ? encoding : done;
      if (typeof then === 'function') process.nextTick(then as () => void);
      return true;
    }) as typeof process.stdout.write;
  process.stdout.write = redirect('info');
  process.stderr.write = redirect('error');
}
/** Resolves once everything told so far is on its way. */
export const flushed = () => new Promise<void>((done) => write('', () => done()));
