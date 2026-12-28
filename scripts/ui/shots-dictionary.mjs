// Define Word in Chrome: node scripts/ui/shots-dictionary.mjs <out-dir>
import { shots } from './harness.mjs';

await shots(4898, async ({ page, call, shot, press, type, top }) => {
  await call('settings.set', { key: 'compactMode', value: false });
  await call('dev.show');
  await type('define word');
  await top('Define Word');
  await press('Enter');
  await shot('dictionary-empty');
  await type('mango');
  await page.waitForSelector('.definition');
  await shot('dictionary-mango');
  await type('good');
  await page.waitForFunction(() => document.querySelector('.definition h1')?.textContent.startsWith('good'));
  await page.evaluate(() => (document.querySelector('.scroller').scrollTop = 300));
  await shot('dictionary-scrolled');
  await type('good ');
  await press('Control+p');
  await shot('dictionary-scopes');
  await press('ArrowDown');
  await press('Enter');
  await shot('dictionary-thesaurus');
  await press('Control+k');
  await shot('dictionary-actions');
  await press('Escape');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('dictionary-light');
});
