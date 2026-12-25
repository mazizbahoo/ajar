// Screenshots the interface in Chrome against the dev core: node scripts/ui/shots.mjs <out-dir>
// It checks how the interface looks and answers keys. It proves nothing about Windows.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const { chromium } = createRequire(import.meta.url)('playwright');

const out = process.argv[2] ?? 'shots';
const port = 4871;
mkdirSync(out, { recursive: true });
const data = mkdtempSync(join(tmpdir(), 'ajar-shots-'));
const core = spawn('target/debug/ajar-dev', [String(port)], { env: { ...process.env, AJAR_DEV_DATA: data }, stdio: ['ignore', 'pipe', 'inherit'] });
await new Promise((ready) => core.stdout.once('data', ready));
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1000, height: 560 }, deviceScaleFactor: 2 });
  page.setDefaultTimeout(5000);
  const problems = [];
  page.on('pageerror', (e) => problems.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && problems.push(m.text()));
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
