// Starts the real host the way the app does, and answers what it asks.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const HOST = fileURLToPath(new URL('../dist/host.cjs', import.meta.url));
export async function host(t, source, launch = {}, answers = {}, files = {}) {
  const home = mkdtempSync(join(tmpdir(), 'ajar-host-'));
  for (const f of ['assets', 'support', 'cache']) mkdirSync(join(home, f));
  const file = join(home, 'command.js');
  writeFileSync(file, `const React = require('react'); const h = React.createElement; const api = require('@raycast/api');\n${source}`);
  for (const [name, text] of Object.entries(files)) writeFileSync(join(home, name), text);
  const child = spawn(process.execPath, [HOST], { stdio: ['pipe', 'pipe', 'inherit'] });
  const heard = [];
  const stray = [];
  const waiting = [];
  const rows = new Map();
  const send = (m) => child.stdin.write(`${JSON.stringify(m)}\n`);
  const tell = (method, params) => send({ method, params });
  const look = () => {
    for (const w of [...waiting]) {
      const at = heard.findIndex(w.fits);
      if (at < 0) continue;
      const [m] = heard.splice(at, 1);
      waiting.splice(waiting.indexOf(w), 1);
      clearTimeout(w.timer);
      w.yes(m);
    }
  };
  createInterface({ input: child.stdout }).on('line', (line) => {
    if (!line) return;
    let m;
    try {
      m = JSON.parse(line);
    } catch {
      return void stray.push(line);
    }
    if (m.id !== undefined) {
      const a = answers[m.method];
      const result = typeof a === 'function' ? a(m.params) : a;
      send(result instanceof Error ? { id: m.id, error: result.message } : { id: m.id, result: result ?? null });
    }
    // As the app does: rows it was sent before stay until a screen no longer names them.
    if (m.method === 'screen' && m.params.items) {
      m.params.items.forEach((i) => rows.set(i.key, i));
      m.params.sections.forEach((s) => (s.items = s.items.map((key) => rows.get(key))));
    }
    heard.push(m);
    look();
  });
  const next = (method, fits = () => true) =>
    new Promise((yes, no) => {
      const timer = setTimeout(() => no(new Error(`no ${method}; heard ${JSON.stringify(heard).slice(0, 1500)}`)), 5000);
      waiting.push({ fits: (m) => m.method === method && fits(m.params), yes: (m) => yes(m.params), timer });
      look();
    });
  const ended = new Promise((yes) => child.on('exit', yes));
  t.after(async () => {
    child.kill();
    // Windows keeps a folder that a program still stands in.
    await ended;
    rmSync(home, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
  });
  const start = {
    file, mode: 'view', name: 'command', extension: 'test', title: 'Command', owner: 'someone', assets: join(home, 'assets'),
    support: join(home, 'support'), cache: join(home, 'cache'), version: '1.104.0', dark: true, large: false, development: false,
    type: 'userInitiated', preferences: {}, arguments: {}, ...launch,
  };
  await next('ready');
  tell('start', start);
  return {
    home, tell, next, heard, stray,
    screen: (fits) => next('screen', fits),
    run: (node) => tell('event', { node, prop: 'run' }),
    event: (node, prop, ...args) => tell('event', { node, prop, args }),
  };
}
