// Whether the glass is glass: starts the real app over a wallpaper of two colours, turns transparency on and off in Windows
// and in Ajar, and reads the colours that end up on the screen. Also whether anything moves with animations off.
//   node scripts/windows/glass.mjs [pictures]    with `pictures` it also takes some over a drawn forest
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

/** A bitmap of 24 bits. `at` answers with blue, green and red. */
function bitmap(width, height, at) {
  const row = { length: Math.ceil((width * 3) / 4) * 4 };
  const body = Buffer.alloc(row.length * height);
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) body.set(at(x / width, 1 - y / height), y * row.length + x * 3);
  const head = Buffer.alloc(54);
  head.write('BM');
  head.writeUInt32LE(54 + row.length * height, 2);
  head.writeUInt32LE(54, 10);
  head.writeUInt32LE(40, 14);
  head.writeInt32LE(width, 18);
  head.writeInt32LE(height, 22);
  head.writeUInt16LE(1, 26);
  head.writeUInt16LE(24, 28);
  return Buffer.concat([head, body]);
}
const picture = resolve(out, 'wallpaper.bmp');
// Red on the left, blue on the right.
writeFileSync(picture, bitmap(1920, 1080, (x) => (x < 0.5 ? [40, 40, 230] : [230, 60, 40])));
await ask('animations 1');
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
    // Chosen in Ajar, it needs nothing from Windows.
    await ask('transparency 0');
    await wait(800);
    await set('background', 'translucent');
    await expect(`${kind}-5-translucent-in-ajar-while-open`, 'glass');
    await turn(false);
    await turn(true);
    await expect(`${kind}-6-translucent-in-ajar`, 'glass');
    await set('background', 'solid');
    await expect(`${kind}-7-solid-in-ajar`, 'solid');
    await set('background', 'followWindows');
  }
  if (process.argv[2] === 'pictures') {
    // Dark trunks before a blue light, drawn here.
    const noise = (n) => Math.abs(Math.sin(n * 127.1) * 43758.5453) % 1;
    const forest = bitmap(1920, 1080, (x, y) => {
      const light = Math.exp(-((x - 0.72) ** 2) / 0.05) * (0.5 + 0.5 * y) + 0.35 * Math.exp(-((x - 0.25) ** 2) / 0.02);
      const bend = x + 0.012 * Math.sin(y * 5 + Math.floor(x * 14));
      const cell = Math.floor(bend * 14);
      const inside = Math.abs(bend * 14 - cell - 0.5) < 0.16 + 0.2 * noise(cell);
      const dim = inside ? 0.16 : 0.55 + 0.75 * light;
      return [Math.min(255, 215 * dim + 24), Math.min(255, 125 * dim * (0.6 + light * 0.7) + 12), Math.min(255, 92 * dim * (1.1 - y * 0.4) + 14)];
    });
    // Bright bent tubes on black.
    const tubes = bitmap(1920, 1080, (x, y) => {
      let light = 0;
      for (const [cx, cy, w, h] of [[0.02, 0.62, 0.14, 0.5], [0.5, 0.28, 0.24, 0.13], [0.47, 0.98, 0.2, 0.3], [1.02, 0.2, 0.16, 0.5]]) {
        const r = 0.09;
        const dx = Math.max(0, Math.abs(x - cx) - w + r) * 1.78;
        const dy = Math.max(0, Math.abs(y - cy) - h + r);
        const inward = r - Math.hypot(dx, dy);
        if (inward > 0 && inward < 0.075) light = Math.max(light, 190 * (1 - inward / 0.075) ** 1.3 + 8);
      }
      return [light * 1.08, light * 0.99, light * 0.97].map((v) => Math.min(255, v));
    });
    await call('settings.set', { key: 'appearance', value: 'dark' });
    const looks = [
      ['windows-on', 'followWindows', 1],
      ['windows-off', 'followWindows', 0],
      ['ajar-translucent-windows-off', 'translucent', 0],
      ['ajar-solid', 'solid', 1],
    ];
    for (const [scene, bits] of [['forest', forest], ['tubes', tubes]]) {
      const path = resolve(out, `${scene}.bmp`);
      writeFileSync(path, bits);
      await turn(false);
      await ask(`wallpaper ${path}`);
      await wait(2500);
      for (const [name, background, transparency] of scene === 'tubes' ? looks : looks.slice(2, 3)) {
        await ask(`transparency ${transparency}`);
        await set('background', background);
        for (const compact of [true, false]) {
          await turn(false);
          await set('compactMode', compact);
          await turn(true);
          await wait(900);
          await ask(`shot ${out}\\picture-${scene}-${name}-${compact ? 'bar' : 'panel'}.png`);
        }
      }
    }
    await set('background', 'translucent');
    await turn(false);
    await turn(true);
    await page.locator('input').first().fill('107.1428571-7');
    await wait(1200);
    await ask(`shot ${out}\\picture-tubes-calculator.png`);
    await page.locator('input').first().fill('');
    await wait(500);
    await page.keyboard.press('Control+k');
    await wait(900);
    await ask(`shot ${out}\\picture-actions.png`);
    await page.keyboard.press('Escape');
    await turn(false);
  }
  // The picture stands still while the window moves over it: well to the right there is nothing red behind it any more.
  await set('background', 'translucent');
  await set('paletteDraggable', true);
  await turn(false);
  await ask(`wallpaper ${picture}`);
  await wait(2000);
  await turn(true);
  await wait(500);
  try {
    const [x, y, room] = await page.evaluate(() => {
      const r = document.querySelector('.header-icon').getBoundingClientRect();
      return [screenX + r.x + r.width / 2, screenY + r.y + r.height / 2, screen.width].map((v) => v * devicePixelRatio);
    });
    await ask(`drag ${Math.round(x)} ${Math.round(y)} ${Math.round(room * 0.56)} ${Math.round(y + 90)}`);
    const [left] = await sides();
    await ask(`shot ${out}\\dragged.png`);
    if (!(left[2] - left[0] > 25)) throw new Error(`left is ${left}`);
    console.log(`ok    the glass stays in place while it is dragged: left ${left}`);
  } catch (e) {
    failed += 1;
    console.log(`FAIL  dragged: ${e.message.split('\n')[0]}`);
  }
  await set('paletteDraggable', false);
  // The picture is taken on the way in, and must not be felt.
  const times = [];
  for (let i = 0; i < 9; i++) {
    await turn(false);
    await wait(300);
    const painted = page.evaluate(
      () =>
        new Promise((done) => {
          const look = () => (document.querySelector('.panel[data-visible]') ? requestAnimationFrame(() => done(Date.now())) : requestAnimationFrame(look));
          look();
        }),
    );
    await wait(100);
    const from = Date.now();
    await ask('press alt+space');
    times.push((await painted) - from);
    await wait(300);
  }
  times.sort((a, b) => a - b);
  if (times[4] > 100) failed += 1;
  console.log(`${times[4] > 100 ? 'FAIL ' : 'ok   '} from the key to the first picture: ${times[4]} ms, at worst ${times[8]}`);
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
