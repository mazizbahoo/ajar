// The interface in Chrome against the dev core, for the screenshot scripts beside this file.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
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
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1000, height: 560 }, deviceScaleFactor: 2 });
    page.setDefaultTimeout(5000);
    // A 404 is a picture this computer can't draw; the interface shows a glyph then.
    const problems = [];
    const watch = (p) => {
      p.on('pageerror', (e) => problems.push(String(e)));
      p.on('console', (m) => m.type() === 'error' && !m.text().includes('404') && problems.push(m.text()));
    };
    watch(page);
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
      watch(other);
      await other.goto(`http://127.0.0.1:${port}/?view=${view}`);
      return other;
    };
    await page.goto(`http://127.0.0.1:${port}/?view=palette`);
    await page.waitForSelector('.panel', { state: 'attached', timeout: 5000 });
    await story({ page, call, shot, press, type, top, open, out, data, home });
    if (problems.length) throw new Error(problems.join('\n'));
    console.log('ok');
  } finally {
    await browser.close();
    core.kill();
    rmSync(data, { recursive: true, force: true });
  }
}
