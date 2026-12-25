// Prints PARITY.md totals, or updates rows: parity.mjs set <id>[,<id>…] <status> "<proof or reason>"
import { readFileSync, writeFileSync } from 'node:fs';
const file = new URL('../PARITY.md', import.meta.url);
const STATUSES = ['done', 'partial', 'impossible', 'to do'];
let lines = readFileSync(file, 'utf8').split('\n');
const [cmd, ids, status, ...note] = process.argv.slice(2);
if (cmd === 'set') {
  if (!STATUSES.includes(status)) throw new Error(`status must be one of ${STATUSES.join(', ')}`);
  const text = note.join(' ').replaceAll('|', '/').trim();
  if (status !== 'to do' && !text) throw new Error('a proof or reason is required');
  const wanted = new Set(ids.split(','));
  lines = lines.map((l) => {
    const c = l.split(' | ');
    const id = l.startsWith('| ') ? c[0].slice(2) : '';
    if (!wanted.delete(id)) return l;
    return `| ${id} | ${c[1]} | ${c[2]} | ${status} | ${text} |`;
  });
  if (wanted.size) throw new Error(`unknown rows: ${[...wanted].join(', ')}`);
  writeFileSync(file, lines.join('\n'));
}
const totals = {};
let section = '';
for (const l of lines) {
  if (l.startsWith('## ')) section = l.slice(3);
  const m = /^\| [A-Z]-\S+ .* \| (done|partial|impossible|to do) \|/.exec(l);
  if (m) ((totals[section] ??= { done: 0, partial: 0, impossible: 0, 'to do': 0 })[m[1]] += 1);
}
console.table(totals);
