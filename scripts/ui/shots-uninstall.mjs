// Uninstall Application in Chrome: node scripts/ui/shots-uninstall.mjs <out-dir>
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4880, async ({ page, call, shot, press, type, top, open, home }) => {
  const write = (path, bytes) => {
    mkdirSync(dirname(join(home, path)), { recursive: true });
    writeFileSync(join(home, path), typeof bytes === 'string' ? bytes : Buffer.alloc(bytes));
  };
  write('Program Files/Harbour/harbour.exe', 48_300_000);
  write('AppData/Roaming/Harbour/settings.json', 3_200);
  write('AppData/Local/Harbour/cache.bin', 7_900_000);
  write('AppData/Local/harbour.log', 21_400);
  write('Desktop/Harbour.lnk', join(home, 'Program Files/Harbour/harbour.exe'));
  await call('settings.set', { key: 'compactMode', value: false });
  await call('dev.app', { name: 'Harbour', path: join(home, 'Program Files/Harbour/harbour.exe'), guarded: join(home, 'AppData/Local/Harbour') });
  await call('dev.show');
  await type('harbour');
  await top('Harbour');
  await press('Control+K');
  await shot('uninstall-from-launcher');
  await page.keyboard.type('uninstall');
  await press('Enter');
  await page.waitForSelector('.row-check');
  await shot('uninstall');
  await page.locator('.row-check').last().click();
  await press('ArrowDown');
  await press('Control+K');
  await shot('uninstall-actions');
  await press('Escape');
  const dialog = await open('dialog', 600, 400);
  await press('Enter');
  await dialog.waitForSelector('button');
  await dialog.waitForTimeout(400);
  await dialog.screenshot({ path: join(process.argv[2] ?? 'shots', 'uninstall-question.png') });
  await call('dialog.choose', { i: 1 });
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('uninstall-light');
});
