// Which texts on the screens never went through the translator: node scripts/ui/texts.mjs
// Names of apps, files and samples are listed too; what matters is anything of our own.
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const dir = mkdtempSync(join(tmpdir(), 'ajar-texts-'));
const all = readdirSync('scripts/ui').filter((f) => f.startsWith('shots'));
const run = (script) =>
  new Promise((done) => {
    const p = spawn('node', [join('scripts/ui', script), join(dir, 'shots')], { env: { ...process.env, AJAR_TEXTS: dir }, stdio: ['ignore', 'ignore', 'inherit'] });
    p.on('exit', (code) => (code && console.error(`${script} failed`), done()));
  });
// A few at a time, so none runs out of patience.
await Promise.all([0, 1, 2, 3].map(async () => {
  for (let next = all.shift(); next; next = all.shift()) await run(next);
}));
const seen = new Map();
const said = new Set();
for (const f of readdirSync(dir).filter((f) => f.endsWith('.json'))) {
  const got = JSON.parse(readFileSync(join(dir, f), 'utf8'));
  got.said.forEach((t) => said.add(t.trim()));
  for (const s of got.seen) seen.set(...s.split('\t'));
}
for (const [text, where] of [...seen].sort((a, b) => a[1].localeCompare(b[1]))) {
  if (!said.has(text)) console.log(`${where}\t${text.slice(0, 120)}`);
}
