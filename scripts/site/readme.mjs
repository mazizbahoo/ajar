// Makes the README's pictures from our own app, over a wallpaper of 632 × 356 pixels: node scripts/site/readme.mjs <wallpaper.png>
// Needs `cargo build -p ajar-app --bin ajar-dev` and `npm run build:ui` first. The website has its own: shots.mjs.
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
const { chromium } = createRequire(import.meta.url)('playwright');

/** Script, picture, and its name in docs/images. */
const PICKS = [
  ['shots', 'root', 'launcher'],
  ['shots', 'clip-image', 'clipboard'],
  ['shots-files', 'files-picture', 'files'],
  ['shots-widgets', 'widgets-weather-clocks', 'widgets'],
  ['shots-extensions', 'ext-list-detail', 'extension'],
];
const env = {
  ...process.env,
  AJAR_VIEWPORT: '{"width":1264,"height":712}',
  // Three times its size with its pixels kept sharp, so that the planet stands half behind the glass.
  AJAR_BACKDROP: `#000 url(${resolve(process.argv[2])}) 0 50% / 1896px 1068px no-repeat`,
  // The glass as the app draws it on Windows: src-tauri/src/backdrop.rs and --panel-ground in ui/src/base.css.
  AJAR_STYLE: `
    body { image-rendering: pixelated; }
    html[data-host='browser'][data-view='palette'] #root { padding-top: 119px; }
    html[data-host='browser'][data-theme='dark'] { --panel-ground: rgb(37 37 38 / 0.6); }
    html[data-host='browser'] :is(.panel-ground, .capsule, .bead) { backdrop-filter: blur(14px) !important; }`,
};
const dir = mkdtempSync(join(tmpdir(), 'readme-shots-'));
const run = (script) =>
  new Promise((done, fail) => spawn('node', [`scripts/ui/${script}.mjs`, join(dir, script)], { env, stdio: ['ignore', 'ignore', 'inherit'] }).on('exit', (code) => (code ? fail(new Error(`${script} failed`)) : done())));
try {
  const scripts = [...new Set(PICKS.map(([s]) => s))];
  while (scripts.length) await Promise.all(scripts.splice(0, 3).map(run));
  const browser = await chromium.launch();
  const page = await browser.newPage();
  for (const [script, picture, name] of PICKS) {
    const png = readFileSync(join(dir, script, `${picture}.png`)).toString('base64');
    const webp = await page.evaluate(async (data) => {
      const img = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
      const c = new OffscreenCanvas(img.width, img.height);
      c.getContext('2d').drawImage(img, 0, 0);
      const bytes = new Uint8Array(await (await c.convertToBlob({ type: 'image/webp', quality: 0.88 })).arrayBuffer());
      let s = '';
      for (const b of bytes) s += String.fromCharCode(b);
      return btoa(s);
    }, png);
    writeFileSync(`docs/images/${name}.webp`, Buffer.from(webp, 'base64'));
  }
  await browser.close();
} finally {
  rmSync(dir, { recursive: true, force: true });
}
