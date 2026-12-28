// The interface in Chrome against the dev core, for the screenshot scripts beside this file.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const { chromium } = createRequire(import.meta.url)('playwright');

/** A second of A4, as the smallest sound file there is. */
export function tone(path) {
  const rate = 8000;
  const b = Buffer.alloc(44 + rate);
  b.write('RIFF', 0); b.writeUInt32LE(36 + rate, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate, 28);
  b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34); b.write('data', 36); b.writeUInt32LE(rate, 40);
  for (let i = 0; i < rate; i++) b[44 + i] = 128 + 60 * Math.sin((2 * Math.PI * 440 * i) / rate);
  writeFileSync(path, b);
  return path;
}

/** In the page: tells every text and label that comes up, but not what is typed or what `t()` made. */
function listenToTexts() {
  const told = new Set();
  window.addEventListener('DOMContentLoaded', () => {
    const look = () => {
      const all = [];
      const add = (t, e) => {
        const text = t?.trim();
        if (text && /\p{L}{2}/u.test(text) && !told.has(text) && !window.uiTexts?.has(text)) {
          told.add(text);
          all.push(`${text}\t${e.closest('[class]')?.getAttribute('class') ?? e.tagName}`);
        }
      };
      const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
      for (let n = walk.nextNode(); n; n = walk.nextNode()) {
        if (n.nodeType === 3) add(n.data, n.parentElement);
        else for (const a of ['aria-label', 'title', 'placeholder', 'alt']) add(n.getAttribute(a), n);
      }
      if (all.length) window.seenText(all);
    };
    let waits = false;
    new MutationObserver(() => {
      if (waits) return;
      waits = true;
      setTimeout(() => ((waits = false), look()), 30);
    }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true });
  });
}

/** Runs `story` on a fresh core with a home folder of its own; every script has its own port, so they can run at once. */
export async function shots(port, story) {
  const out = process.argv[2] ?? 'shots';
  mkdirSync(out, { recursive: true });
  const data = mkdtempSync(join(tmpdir(), 'ajar-shots-'));
  const home = join(data, 'home');
  mkdirSync(home);
  const env = { ...process.env, AJAR_DEV_DATA: join(data, 'data'), AJAR_DEV_HOME: home };
  const core = spawn('target/debug/ajar-dev', [String(port)], { env, stdio: ['ignore', 'pipe', 'inherit'] });
  await new Promise((ready) => core.stdout.once('data', ready));
  const browser = await chromium.launch({ args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream=device-count=2'] });
  try {
    const page = await browser.newPage({ viewport: process.env.AJAR_VIEWPORT ? JSON.parse(process.env.AJAR_VIEWPORT) : { width: 1000, height: 560 }, deviceScaleFactor: 2 });
    page.setDefaultTimeout(5000);
    // A 404 is a picture this computer can't draw; the interface shows a glyph then.
    const problems = [];
    // For `texts.mjs`: whatever any window shows.
    const seen = new Set();
    const audits = process.env.AJAR_TEXTS;
    const watch = async (p) => {
      // The website's pictures stand on its own evening sky, and the README's on a picture, which is too large for the environment.
      const backdrop = process.env.AJAR_BACKDROP?.replace(/url\((.+?)\)/, (_, file) => `url(data:image/png;base64,${readFileSync(file, 'base64')})`);
      if (backdrop) await p.addInitScript((css) => window.addEventListener('DOMContentLoaded', () => document.head.append(Object.assign(document.createElement('style'), { textContent: css }))), `html[data-host='browser']:not([data-view='chat'], [data-view='settings']) body { background: ${backdrop} !important; } ${process.env.AJAR_STYLE ?? ''}`);
      if (audits) {
        await p.exposeFunction('seenText', (all) => all.forEach((t) => seen.add(t)));
        await p.addInitScript(listenToTexts);
      }
      p.on('pageerror', (e) => problems.push(String(e)));
      p.on('console', (m) => m.type() === 'error' && !m.text().includes('404') && problems.push(m.text()));
    };
    await watch(page);
    const call = (command, args = {}) => page.evaluate(([c, a]) => fetch(`/invoke/palette/${c}`, { method: 'POST', body: JSON.stringify(a) }), [command, args]);
    const shot = async (name) => {
      await page.waitForTimeout(350);
      await page.screenshot({ path: join(out, `${name}.png`) });
    };
    // Slower than the interface answers, as a person is.
    const press = async (key) => {
      await page.keyboard.press(key);
      await page.waitForTimeout(80);
    };
    const type = async (text) => {
      await press('Control+A');
      await page.keyboard.type(text);
      await page.waitForTimeout(80);
    };
    const top = (title) => page.waitForFunction((t) => document.querySelector('.row .row-title')?.textContent === t, title);
    /** Another of the app's windows. */
    const open = async (view, width, height) => {
      const other = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
      other.setDefaultTimeout(5000);
      await watch(other);
      await other.goto(`http://127.0.0.1:${port}/?view=${view}`);
      return other;
    };
    await page.goto(`http://127.0.0.1:${port}/?view=palette`);
    await page.waitForSelector('.panel', { state: 'attached', timeout: 5000 });
    await story({ page, call, shot, press, type, top, open, out, data, home });
    if (audits) {
      const said = await call('dev.said').then(() => page.evaluate(() => fetch('/invoke/palette/dev.said', { method: 'POST', body: '{}' }).then((r) => r.json())));
      writeFileSync(join(audits, `${port}.json`), JSON.stringify({ seen: [...seen], said: said.ok }));
    }
    if (problems.length) throw new Error(problems.join('\n'));
    console.log('ok');
  } finally {
    await browser.close();
    core.kill();
    rmSync(data, { recursive: true, force: true });
  }
}
