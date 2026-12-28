// Search Files and Quick Look in Chrome: node scripts/ui/shots-files.mjs <out-dir>
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shots, tone } from './harness.mjs';

await shots(4872, async ({ page, call, shot, press, type, top, open, out, home }) => {
  for (const d of ['Projects/boat/src', 'Projects/garden/src', 'Pictures']) mkdirSync(join(home, d), { recursive: true });
  copyFileSync('brand/png/logo-512.png', join(home, 'Pictures/boat plan.png'));
  tone(join(home, 'Pictures/boat horn.wav'));
  writeFileSync(join(home, 'Projects/boat/boat notes.md'), '# The boat\n\nSand the hull before the first coat.\n' + '- one more thing to do\n'.repeat(40));
  writeFileSync(join(home, 'Projects/boat/boat parts.zip'), 'PK');
  await call('settings.set', { key: 'compactMode', value: false });
  // It is on from the start, before these files were there.
  await call('settings.set', { key: 'fileSearchEnabled', value: false });
  await call('settings.set', { key: 'fileSearchEnabled', value: true });
  await call('dev.show');
  await type('search files');
  await top('Search Files');
  await press('Enter');
  await page.waitForSelector('.clip-preview');
  await shot('files-recent');
  await type('boat');
  await top('Projects/boat');
  await shot('files-folder');
  const select = async (name) => {
    await page.locator('.row', { hasText: name }).first().click();
    await page.waitForTimeout(200);
  };
  for (const [name, file] of [['boat notes.md', 'files-text'], ['boat plan.png', 'files-picture'], ['boat horn.wav', 'files-audio'], ['boat parts.zip', 'files-none']]) {
    await select(name);
    await shot(file);
  }
  await select('boat notes.md');
  await press('Control+K');
  await shot('files-actions');
  await press('Escape');
  const quick = await open('quicklook', 1100, 1000);
  for (const [name, file] of [['boat notes.md', 'quicklook-text'], ['boat plan.png', 'quicklook-picture'], ['boat horn.wav', 'quicklook-audio']]) {
    await select(name);
    await press('Control+Y');
    await quick.waitForSelector('.quicklook');
    await quick.waitForTimeout(500);
    await quick.screenshot({ path: join(out, `${file}.png`) });
    await quick.keyboard.press('Escape');
    await quick.waitForSelector('.quicklook', { state: 'detached' });
  }
  await press('Control+P');
  await shot('files-filter');
  await press('Escape');
  await type('zzzz');
  await shot('files-empty');
  await type('');
  await press('Backspace');
  await press('Escape');
  await call('dev.show');
  await type('boat');
  await page.waitForFunction(() => document.body.textContent.includes('Files'));
  await shot('launcher-files');
});
