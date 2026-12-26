// Rooms in Chrome: Switch Room, the picker, the preview and the pill: node scripts/ui/shots-rooms.mjs <out-dir>
import { join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4879, async ({ page, call, shot, press, type, top, open, out }) => {
  await call('settings.set', { key: 'compactMode', value: false });
  await call('settings.set', { key: 'windowManagementEnabled', value: true });
  await call('dev.windows', [
    ['visual studio code', 'tides.rs — harbour', [100, 80, 900, 700]],
    ['microsoft edge', 'Tide tables for the North Sea', [300, 60, 1000, 800]],
    ['windows terminal', 'cargo test', [600, 300, 700, 500]],
    ['paint', 'Untitled', [200, 200, 600, 400]],
    ['notepad', '', [900, 500, 500, 400]],
  ]);
  // Both displays, in half the pixels, as on a screen at 200%.
  const preview = await open('preview', 1400, 500);
  const hud = await open('hud', 600, 228);
  const snap = async (name) => {
    await preview.waitForTimeout(450);
    await preview.screenshot({ path: join(out, `${name}.png`), clip: { x: 0, y: 0, width: 800, height: 500 } });
  };
  const make = async (name, windows) => {
    await call('dev.show');
    await type('switch room');
    await top('Switch Room');
    await press('Enter');
    await page.waitForFunction(() => document.querySelector('input')?.placeholder.startsWith('Search rooms'));
    if (name === 'Harbour') await shot('rooms-none');
    await type(name);
    await page.waitForSelector(`text=Create Room “${name}”`);
    if (name === 'Harbour') await shot('rooms-create');
    await press('Enter');
    await page.waitForSelector('.row-place');
    for (const w of windows) {
      await type(w);
      await press('Enter');
    }
    await type(' ');
    await press('Backspace');
  };
  await make('Harbour', ['tides.rs', 'north sea', 'cargo']);
  await type('spot');
  await press('Enter');
  await shot('room-picker-app');
  await press('Enter');
  await type(' ');
  await press('Backspace');
  await shot('room-picker');
  await snap('room-preview-picked');
  await press('Control+K');
  await shot('room-picker-actions');
  await press('Escape');
  await press('Control+Enter');
  await preview.waitForSelector('.room-preview', { state: 'detached' });
  await make('Painting', ['untitled']);
  await press('Control+Enter');
  await preview.waitForSelector('.room-preview', { state: 'detached' });
  await call('dev.show');
  await type('painting');
  await top('Painting');
  await shot('room-in-launcher');
  await press('Enter');
  await hud.waitForSelector('.hud[data-tone=room]');
  await hud.waitForTimeout(300);
  await hud.screenshot({ path: join(out, 'hud-room.png') });
  await call('dev.show');
  await type('switch room');
  await press('Enter');
  await page.waitForFunction(() => document.querySelectorAll('.row[data-style=room]').length === 2);
  await preview.waitForSelector('.room-card');
  await shot('rooms');
  await snap('room-preview');
  await press('Tab');
  await shot('rooms-tab');
  await snap('room-preview-next');
  await press('Control+K');
  await shot('rooms-actions');
  await press('Escape');
  await press('Escape');
  await call('settings.set', { key: 'navigationEnabled', value: true });
  await call('dev.show');
  await type('switch windows');
  await top('Switch Windows');
  await press('Enter');
  await page.waitForSelector('.row[data-style=window]');
  await press('ArrowDown');
  await press('Control+Shift+M');
  await page.waitForFunction(() => document.querySelectorAll('.row[data-style=minimized]').length > 0);
  await shot('switcher');
  await press('Control+K');
  await shot('switcher-actions');
  await press('Escape');
  await type('zzz');
  await shot('switcher-nothing');
  await call('palette.hide');
  await call('dev.show');
  await type('search menu');
  await top('Search Menu Bar Items');
  await press('Enter');
  await page.waitForSelector('.row[data-style=menu]');
  await shot('menus');
  await type('export');
  await shot('menus-search');
  await call('palette.hide');
  await call('dev.show');
  await type('switch room');
  await top('Switch Room');
  await press('Enter');
  await preview.waitForSelector('.room-card');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('rooms-light');
  await snap('room-preview-light');
});
