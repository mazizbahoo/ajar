// Makes the website's pictures from our own app: runs the screenshot scripts and keeps the chosen ones as WebP.
// Needs `cargo build -p ajar-app --bin ajar-dev` and `npm run build:ui` first.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const { chromium } = createRequire(import.meta.url)('playwright');

// script, picture, name on the site, and the part to keep in CSS pixels (0 is the full width, and all of it when left out)
const PICKS = [
  ['shots', 'clip-image', 'clipboard'],
  ['shots', 'root', 'launcher'],
  ['shots-chat', 'chat-window', 'chat'],
  ['shots-chat', 'chat-window-light', 'chat-light'],
  ['shots-notes', 'notes-light', 'notes'],
  ['shots-widgets', 'widgets-weather-clocks', 'widgets'],
  ['shots-files', 'files-picture', 'files'],
  ['shots-quick-actions', 'quick-action-diff', 'quick-action', [0, 0, 0, 250]],
  ['shots-calendar', 'calendar-1-root', 'calendar'],
  ['shots-settings', 'settings-layout-editor', 'layout'],
  ['shots-extensions', 'ext-list-detail', 'extension'],
];
const env = { ...process.env, AJAR_BACKDROP: 'radial-gradient(60% 90% at 78% 0%, #c4a7ff 0%, transparent 60%), radial-gradient(70% 90% at 10% 100%, #3b1d8f 0%, transparent 70%), linear-gradient(115deg, #2a1467 0%, #6b34d6 55%, #f0a58f 130%)' };
const dir = mkdtempSync(join(tmpdir(), 'site-shots-'));
const run = (script) =>
  new Promise((done, fail) => spawn('node', [`scripts/ui/${script}.mjs`, join(dir, script)], { env, stdio: ['ignore', 'ignore', 'inherit'] }).on('exit', (code) => (code ? fail(new Error(`${script} failed`)) : done())));
try {
  const scripts = [...new Set(PICKS.map(([s]) => s))];
  while (scripts.length) await Promise.all(scripts.splice(0, 3).map(run));
  const browser = await chromium.launch();
  const page = await browser.newPage();
  mkdirSync('website/public/shots', { recursive: true });
  const sizes = {};
  for (const [script, picture, name, part] of PICKS) {
    const png = readFileSync(join(dir, script, `${picture}.png`)).toString('base64');
    const made = await page.evaluate(async ([data, part]) => {
      const img = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
      const [x, y, w, h] = part ? [part[0] * 2, part[1] * 2, part[2] * 2 || img.width, part[3] * 2] : [0, 0, img.width, img.height];
      const c = new OffscreenCanvas(w, h);
      c.getContext('2d').drawImage(img, -x, -y);
      const bytes = new Uint8Array(await (await c.convertToBlob({ type: 'image/webp', quality: 0.86 })).arrayBuffer());
      let s = '';
      for (const b of bytes) s += String.fromCharCode(b);
      return { w, h, data: btoa(s) };
    }, [png, part]);
    writeFileSync(`website/public/shots/${name}.webp`, Buffer.from(made.data, 'base64'));
    sizes[name] = [made.w, made.h];
  }
  writeFileSync('website/src/shots.json', `${JSON.stringify(sizes, null, 2)}\n`);
  await browser.close();
} finally {
  rmSync(dir, { recursive: true, force: true });
}
