// Takes pictures of the real app over a wallpaper, with transparency on: ci-out/pictures/*.png.
//   node scripts/windows/pictures.mjs [wallpaper]
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, rmSync } from 'node:fs';
import { resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { chromium } from 'playwright-core';

const wallpaper = resolve(process.argv[2] ?? 'scripts/windows/wallpaper.png');
const out = resolve('ci-out/pictures');
const data = resolve('ci-out-data');
mkdirSync(out, { recursive: true });
rmSync(data, { recursive: true, force: true });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const helper = spawn('pwsh', ['-NoProfile', '-File', 'scripts/windows/helper.ps1'], { stdio: ['pipe', 'pipe', 'inherit'] });
const lines = createInterface({ input: helper.stdout })[Symbol.asyncIterator]();
const ask = async (command) => {
  helper.stdin.write(`${command}\n`);
  const { value } = await lines.next();
  if (value?.startsWith('error ')) throw new Error(`${command}: ${value}`);
  return value;
};
const until = async (what, check, limit = 20000) => {
  for (const start = Date.now(); ; await wait(50)) {
    if (await check()) return;
    if (Date.now() - start > limit) throw new Error(`${what} never happened`);
  }
};
const shot = async (name) => {
  await wait(900);
  console.log(name, await ask(`shot ${out}\\${name}.png`));
};

if (!existsSync(wallpaper)) throw new Error(`no wallpaper at ${wallpaper}`);
await ask('animations 1');
await ask('transparency 1');
await ask(`wallpaper ${wallpaper}`);
await ask('clear');
await shot('00-desktop');

const app = spawn(resolve('target/release/ajar.exe'), ['--background'], { stdio: 'inherit', env: { ...process.env, AJAR_DATA: data } });
let browser;
let failed = 0;
try {
  const other = (name) => browser.contexts()[0].pages().find((p) => p.url().includes(`view=${name}`));
  let page;
  await until('the palette page', async () => {
    browser ??= await chromium.connectOverCDP('http://127.0.0.1:9222').catch(() => undefined);
    page = browser && other('palette');
    return page && (await page.$('.panel'));
  }, 60000);
  const call = (command, args = {}) => page.evaluate(([command, args]) => window.__TAURI_INTERNALS__.invoke('call', { command, args }), [command, args]);
  const set = (key, value) => call('settings.set', { key, value });
  const visible = () => page.evaluate(() => !!document.querySelector('.panel[data-visible]'));
  const show = async () => {
    if (!(await visible())) await ask('press alt+space');
    await until('the palette', visible);
  };
  const leave = async () => {
    for (let i = 0; i < 3 && (await visible()); i++) {
      await ask('press alt+space');
      await wait(500);
    }
  };
  const type = async (text) => {
    await show();
    await page.keyboard.press('Control+A');
    await page.keyboard.type(text);
    await wait(500);
  };
  const run = async (query, title) => {
    await type(query);
    await until(title, () => page.evaluate((t) => document.querySelector('.row-title')?.textContent === t, title));
    await page.keyboard.press('Enter');
  };
  /** One that fails must not cost the others. */
  const picture = async (name, take) => {
    try {
      await take();
      await shot(name);
    } catch (e) {
      failed += 1;
      console.log(`FAIL ${name}: ${e.message.split('\n')[0]}`);
      await shot(`${name}-failed`);
    }
  };
  // The guide of the first start, which is not in these pictures.
  await wait(6000);
  await call('onboarding.use').catch(() => {});
  await call('onboarding.finish').catch(() => {});
  await call('hotkeys.set', { action: 'hotkey.togglePalette', text: 'alt+space' }).catch(() => {});
  await wait(1500);
  await ask('press escape');
  await set('background', 'translucent');
  await set('notesEnabled', true);
  await leave();
  for (const text of ['Dinner at eight, bring the tickets', '#7C3AED', 'https://en.wikipedia.org/wiki/Uranus', 'R 25559 km, tilt 97.77 degrees, 13 known rings']) {
    await ask(`copy ${text}`);
    await wait(900);
  }
  await ask(`copyimagefile ${wallpaper}`);
  await wait(2500);

  for (const look of ['dark', 'light']) {
    await set('appearance', look);
    await wait(500);
    await leave();
    await set('compactMode', true);
    await picture(`${look}-1-compact`, show);
    await leave();
    await set('compactMode', false);
    await picture(`${look}-2-launcher`, show);
    await picture(`${look}-3-search`, () => type('set'));
    await picture(`${look}-4-actions`, () => page.keyboard.press('Control+k'));
    await page.keyboard.press('Escape');
    await picture(`${look}-5-calculator`, () => type('25559 km to miles'));
    await picture(`${look}-6-clipboard`, () => run('clipboard history', 'Clipboard History'));
    await leave();
    await picture(`${look}-7-emoji`, () => run('search emoji', 'Search Emoji & Symbols'));
    await leave();
    await picture(`${look}-8-note`, async () => {
      await run('create note', 'Create Note');
      await until('the note', () => other('notes')?.$('.note-text'));
      await wait(900);
      if (look === 'dark') {
        await ask('type # Uranus');
        await ask('press enter');
        await ask('type Seventh from the sun, **tilted** on its side.');
        await ask('press enter');
        await ask('type - 13 known rings');
      }
    });
    await ask('press alt+f4');
    await wait(500);
    await leave();
    await picture(`${look}-9-settings`, async () => {
      await run('ajar settings', 'Ajar Settings');
      await until('the window', () => other('settings')?.$('.settings-card'));
    });
    await ask('press alt+f4');
    await wait(500);
  }
} finally {
  await browser?.close().catch(() => {});
  app.kill();
  helper.stdin.end();
}
process.exit(failed ? 1 : 0);
