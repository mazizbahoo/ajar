// Screenshots the interface in Chrome against the dev core: node scripts/ui/shots.mjs <out-dir>
// It checks how the interface looks and answers keys. It proves nothing about Windows.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
const { chromium } = createRequire(import.meta.url)('playwright');

const out = process.argv[2] ?? 'shots';
const port = 4871;
mkdirSync(out, { recursive: true });
/** A second of A4, as the smallest sound file there is. */
function tone(path) {
  const rate = 8000;
  const b = Buffer.alloc(44 + rate);
  b.write('RIFF', 0); b.writeUInt32LE(36 + rate, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate, 28);
  b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34); b.write('data', 36); b.writeUInt32LE(rate, 40);
  for (let i = 0; i < rate; i++) b[44 + i] = 128 + 60 * Math.sin((2 * Math.PI * 440 * i) / rate);
  writeFileSync(path, b);
  return path;
}
const data = mkdtempSync(join(tmpdir(), 'ajar-shots-'));
const core = spawn('target/debug/ajar-dev', [String(port)], { env: { ...process.env, AJAR_DEV_DATA: data }, stdio: ['ignore', 'pipe', 'inherit'] });
await new Promise((ready) => core.stdout.once('data', ready));
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1000, height: 560 }, deviceScaleFactor: 2 });
  page.setDefaultTimeout(5000);
  // A 404 is a picture this computer can't draw; the interface shows a glyph then.
  const problems = [];
  page.on('pageerror', (e) => problems.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && !m.text().includes('404') && problems.push(m.text()));
  const call = (command, args = {}) => page.evaluate(([c, a]) => fetch(`/invoke/palette/${c}`, { method: 'POST', body: JSON.stringify(a) }), [command, args]);
  const shot = async (name) => {
    await page.waitForTimeout(350);
    await page.screenshot({ path: join(out, `${name}.png`) });
  };
  await page.goto(`http://127.0.0.1:${port}/?view=palette`);
  await page.waitForSelector('.panel', { state: "attached", timeout: 5000 });
  await call('dev.show');
  await page.waitForTimeout(900);
  await shot('compact');
  await call('settings.set', { key: 'compactMode', value: false });
  await shot('root');
  for (const name of ['Paint', 'Photos', 'Microsoft Edge']) {
    await page.keyboard.type(name);
    await page.waitForFunction((n) => document.querySelector('.row .row-title')?.textContent === n, name);
    await page.keyboard.press('Control+Shift+F');
    await page.keyboard.press('Escape');
  }
  await shot('favorites');
  await page.keyboard.down('Control');
  await page.waitForTimeout(500);
  await shot('slots');
  await page.keyboard.up('Control');
  await page.keyboard.press('Control+K');
  await shot('actions');
  await page.keyboard.press('Escape');
  await page.click('.menu-circle');
  await shot('app-menu');
  await page.keyboard.press('Escape');
  for (let i = 0; i < 14; i++) await page.keyboard.press('ArrowDown');
  await shot('scrolled');
  await page.keyboard.type('zzzz');
  await shot('empty');
  await page.keyboard.press('Escape');
  await call('dev.show');
  await page.waitForTimeout(400);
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
  await type('1200 usd * 15%');
  await shot('calc-money');
  await type('72 kg to lb');
  await shot('calc');
  await press('Control+K');
  await shot('calc-actions');
  await press('Escape');
  await press('Control+Enter');
  await type('time in tokyo');
  await press('Control+Shift+Enter');
  await call('dev.show');
  await type('10 usd to eur');
  await page.waitForTimeout(400);
  await shot('calc-offline');
  await type('#ff573380');
  await shot('color');
  await press('Control+K');
  await shot('color-actions');
  await press('Escape');
  await type('calculator history');
  await page.waitForFunction(() => document.querySelector('.row .row-title')?.textContent === 'Calculator History');
  await press('Enter');
  await shot('calc-history');
  await press('Control+Alt+Shift+X');
  await shot('dimmed');
  const dialog = await browser.newPage({ viewport: { width: 420, height: 380 }, deviceScaleFactor: 2 });
  dialog.on('pageerror', (e) => problems.push(String(e)));
  await dialog.goto(`http://127.0.0.1:${port}/?view=dialog`);
  await dialog.waitForSelector('.dialog');
  await dialog.waitForTimeout(500);
  await dialog.screenshot({ path: join(out, 'dialog.png') });
  await dialog.keyboard.press('Escape');
  await page.waitForTimeout(300);
  await press('Escape');
  await press('Escape');

  // Clipboard history, with one entry of every kind.
  const copy = (args) => call('dev.copy', args);
  await copy({ text: '/* Shared by every list. */\nexport function clamp(n: number, low: number, high: number) {\n  return Math.min(Math.max(n, low), high);\n}' });
  await copy({ text: 'https://en.wikipedia.org/wiki/Clipboard_(computing)', from: 'microsoft edge' });
  await copy({ text: 'team@example.com' });
  await copy({ file: resolve('README.md') });
  const gone = join(data, 'gone.pdf');
  writeFileSync(gone, '');
  await copy({ file: gone });
  rmSync(gone);
  await copy({ file: tone(join(data, 'tone.wav')) });
  await copy({ image: join(out, 'root.png'), from: 'snipping tool' });
  await page.waitForTimeout(400);
  await copy({ text: '#7dd3fc80', from: 'visual studio code' });
  await copy({ text: Array.from({ length: 60 }, (_, i) => `Line ${i + 1} of a note that is long enough to scroll.`).join('\n') });
  await type('clipboard history');
  await page.waitForFunction(() => document.querySelector('.row .row-title')?.textContent === 'Clipboard History');
  await press('Enter');
  await page.waitForSelector('.clip-preview');
  await shot('clip-text');
  for (const name of ['clip-color', 'clip-image', 'clip-audio', 'clip-missing', 'clip-file', null, 'clip-link', 'clip-code']) {
    await press('ArrowDown');
    if (name) await shot(name);
  }
  await press('Control+.');
  await page.keyboard.down('Control');
  await page.waitForTimeout(500);
  await shot('clip-pinned');
  await page.keyboard.up('Control');
  await press('Control+K');
  await shot('clip-actions');
  await press('Escape');
  await press('Control+P');
  await shot('clip-filter');
  await press('Escape');
  await press('Control+E');
  const editor = await browser.newPage({ viewport: { width: 420, height: 480 }, deviceScaleFactor: 2 });
  editor.on('pageerror', (e) => problems.push(String(e)));
  await editor.goto(`http://127.0.0.1:${port}/?view=dialog`);
  await editor.waitForSelector('.dialog');
  await editor.waitForTimeout(500);
  await editor.screenshot({ path: join(out, 'clip-edit.png') });
  await editor.keyboard.press('Escape');
  await page.waitForTimeout(300);
  await type('zzzz');
  await shot('clip-empty');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await type('');
  await press('Backspace');
  await press('ArrowDown');
  await press('ArrowDown');
  await shot('clip-light');
  await press('Escape');
  await press('Escape');

  // The emoji picker, dark again.
  await call('dev.show');
  await call('settings.set', { key: 'appearance', value: 'dark' });
  await type('search emoji');
  await page.waitForFunction(() => document.querySelector('.row .row-title')?.textContent === 'Search Emoji & Symbols');
  await press('Enter');
  await page.waitForSelector('.emoji-cell');
  await shot('emoji');
  await press('Control+.');
  for (let i = 0; i < 10; i++) await press('ArrowRight');
  await press('Control+.');
  await press('Alt+Enter');
  await press('ArrowDown');
  await shot('emoji-pinned');
  await press('Control+K');
  await shot('emoji-actions');
  await press('Escape');
  await press('Control+P');
  await shot('emoji-filter');
  await press('Escape');
  await type('heart');
  await shot('emoji-search');
  await press('Control+=');
  await press('Control+=');
  await shot('emoji-large');
  await press('Control+0');
  await type('france');
  await shot('emoji-flag');
  await type('zzzz');
  await shot('emoji-none');
  await type('');
  await press('Backspace');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('emoji-light');
  await press('Escape');
  await press('Escape');
  await call('dev.show');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('light');
  await call('settings.set', { key: 'background', value: 'solid' });
  await shot('light-solid');
  await call('settings.set', { key: 'appearance', value: 'dark' });
  await shot('dark-solid');
  if (problems.length) throw new Error(problems.join('\n'));
  console.log('ok');
} finally {
  await browser.close();
  core.kill();
  rmSync(data, { recursive: true, force: true });
}
