// Whether the glass is glass: starts the real app over a wallpaper of two colours, turns Windows' transparency on and off,
// and reads the colours that end up on the screen. Also whether anything moves with animations off.
// Needs a compositor that draws blur: see "Prepare the desktop" in .github/workflows/windows.yml.
import { spawn } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { chromium } from 'playwright-core';

const out = resolve('ci-out/glass');
const data = resolve('ci-out-glass');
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
const until = async (what, check, limit = 15000) => {
  for (const start = Date.now(); ; await wait(50)) {
    if (await check()) return;
    if (Date.now() - start > limit) throw new Error(`${what} never happened`);
  }
};

/** Red on the left, blue on the right, as a bitmap of 24 bits. */
function wallpaper(width, height) {
  const row = Buffer.alloc(Math.ceil((width * 3) / 4) * 4);
  for (let x = 0; x < width; x++) row.set(x < width / 2 ? [40, 40, 230] : [230, 60, 40], x * 3);
  const head = Buffer.alloc(54);
  head.write('BM');
  head.writeUInt32LE(54 + row.length * height, 2);
  head.writeUInt32LE(54, 10);
  head.writeUInt32LE(40, 14);
  head.writeInt32LE(width, 18);
  head.writeInt32LE(height, 22);
  head.writeUInt16LE(1, 26);
  head.writeUInt16LE(24, 28);
  return Buffer.concat([head, ...Array(height).fill(row)]);
}
const picture = resolve(out, 'wallpaper.bmp');
writeFileSync(picture, wallpaper(1920, 1080));
await ask('animations 1');
// Off when it starts: the brush made then is the one that used to stay black for good.
await ask('transparency 0');
await ask(`wallpaper ${picture}`);
await ask('clear');

const app = spawn(resolve('target/release/ajar.exe'), ['--background'], { stdio: 'inherit', env: { ...process.env, AJAR_DATA: data } });
let browser;
let failed = 0;
try {
  let page;
  await until('the palette page', async () => {
    browser ??= await chromium.connectOverCDP('http://127.0.0.1:9222').catch(() => undefined);
    page = browser?.contexts()[0].pages().find((p) => p.url().includes('view=palette'));
    return page && (await page.$('.panel'));
  }, 40000);
  const call = (command, args = {}) => page.evaluate(([command, args]) => window.__TAURI_INTERNALS__.invoke('call', { command, args }), [command, args]);
  const set = (key, value) => call('settings.set', { key, value });
  const visible = () => page.evaluate(() => !!document.querySelector('.panel[data-visible]'));
  await wait(5000);
  await call('onboarding.use').catch(() => {});
  await call('onboarding.finish').catch(() => {});
  await call('hotkeys.set', { action: 'hotkey.togglePalette', text: 'alt+space' });
  await wait(1200);
  await ask('press escape');
  await set('appearance', 'dark');
  const turn = async (on) => {
    for (let i = 0; i < 4 && (await visible()) !== on; i++) {
      await ask('press alt+space');
      await wait(500);
    }
    if ((await visible()) !== on) throw new Error(`the palette is ${on ? 'hidden' : 'still there'}`);
  };
  /** The colours just inside the panel's left and right edges, where nothing is drawn but its ground. */
  const sides = async () => {
    await wait(700);
    const box = await page.evaluate(() => {
      const r = (document.querySelector('.compact-bar .capsule') ?? document.querySelector('.panel-ground')).getBoundingClientRect();
      const p = devicePixelRatio;
      return { left: (screenX + r.left) * p, right: (screenX + r.right) * p, middle: (screenY + r.top + r.height / 2) * p, p };
    });
    const at = async (x) => (await ask(`colour ${Math.round(x)} ${Math.round(box.middle)}`)).split(' ').map(Number);
    return [await at(box.left + 5 * box.p), await at(box.right - 5 * box.p)];
  };
  const expect = async (name, look) => {
    try {
      const [left, right] = await sides();
      await ask(`shot ${out}\\${name}.png`);
      const says = `left ${left} right ${right}`;
      const isClear = left[0] - left[2] > 25 && right[2] - right[0] > 25;
      const isPlain = [left, right].every((c) => Math.max(...c) - Math.min(...c) < 10 && Math.max(...c) < 60);
      if (!(look === 'glass' ? isClear : isPlain)) throw new Error(`not ${look}: ${says}`);
      console.log(`ok    ${name}: ${says}`);
    } catch (e) {
      failed += 1;
      console.log(`FAIL  ${name}: ${e.message.split('\n')[0]}`);
    }
  };
  for (const compact of [true, false]) {
    const kind = compact ? 'bar' : 'panel';
    await turn(false);
    await set('compactMode', compact);
    await ask('transparency 0');
    await wait(800);
    await turn(true);
    await expect(`${kind}-1-off`, 'solid');
    await turn(false);
    await ask('transparency 1');
    await wait(800);
    await turn(true);
    await expect(`${kind}-2-turned-on-while-hidden`, 'glass');
    await ask('transparency 0');
    await wait(1200);
    await expect(`${kind}-3-turned-off-while-open`, 'solid');
    await ask('transparency 1');
    await wait(1200);
    await expect(`${kind}-4-turned-on-while-open`, 'glass');
  }
  // With animations off nothing may be under way in any frame of an entrance or an exit.
  await set('animationsEnabled', false);
  await turn(false);
  await page.evaluate(() => {
    window.moved = 0;
    const look = () => {
      window.moved += document.getAnimations().length;
      if (window.moved >= 0) requestAnimationFrame(look);
    };
    look();
  });
  for (let i = 0; i < 3; i++) {
    await turn(true);
    await page.keyboard.press('Control+k');
    await wait(200);
    await page.keyboard.press('Escape');
    await turn(false);
  }
  const moved = await page.evaluate(() => window.moved);
  if (moved) failed += 1;
  console.log(`${moved ? 'FAIL ' : 'ok   '} nothing moves with animations off: ${moved}`);
} catch (e) {
  failed += 1;
  console.log(`FAIL  ${e.message.split('\n')[0]}`);
  await ask(`shot ${out}\\failed.png`).catch(() => {});
} finally {
  await browser?.close().catch(() => {});
  app.kill();
  helper.stdin.end();
}
process.exit(failed ? 1 : 0);
