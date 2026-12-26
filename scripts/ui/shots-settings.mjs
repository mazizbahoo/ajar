// The Settings window in Chrome: node scripts/ui/shots-settings.mjs <out-dir>
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4882, async ({ page, call, open, out, home }) => {
  for (const f of ['Desktop', 'Documents', 'Downloads', 'Pictures']) mkdirSync(join(home, f));
  const w = await open('settings', 900, 700);
  await w.waitForSelector('.settings-card');
  const shot = async (name) => {
    await w.waitForTimeout(350);
    await w.screenshot({ path: join(out, `settings-${name}.png`) });
  };
  const go = async (tab, title) => {
    await call('settings.select', { tab });
    await w.waitForFunction((t) => document.querySelector('.settings-detail h1')?.textContent === t, title);
  };
  const down = (y) => w.evaluate((y) => (document.querySelector('.settings-page .scroller').scrollTop = y), y);
  await shot('general');
  await w.locator('.settings-recorder-field').first().click();
  await w.waitForSelector('.settings-callout');
  await w.keyboard.down('Control');
  await shot('recording');
  await w.keyboard.up('Control');
  await w.keyboard.press('Escape');
  await w.waitForSelector('.settings-callout', { state: 'detached' });
  await call('settings.set', { key: 'hyperKeyPhysicalKey', value: 'capsLock' });
  await down(640);
  await shot('general-2');
  await down(1500);
  await shot('general-3');
  await w.keyboard.press('Control+F');
  await w.keyboard.type('gap');
  await w.waitForSelector('.settings-tab small');
  await w.keyboard.press('Enter');
  await w.waitForSelector('.settings-name[data-lit]');
  await shot('search');
  await w.keyboard.press('Control+F');
  await w.keyboard.type('qqqqqq');
  await w.waitForSelector('.settings-none');
  await shot('nothing-found');
  await w.keyboard.press('Escape');
  for (const key of ['clipboardEnabled', 'fileSearchEnabled', 'quicklinksEnabled', 'windowManagementEnabled', 'snippetsEnabled', 'customCommandsEnabled']) await call('settings.set', { key, value: true });
  const pages = { applications: 'Applications', commands: 'Commands', fallbacks: 'Fallbacks', quicklinks: 'Quicklinks', snippets: 'Snippets', clipboard: 'Clipboard', 'file-search': 'File Search', 'window-management': 'Window Management', navigation: 'Navigation', emoji: 'Emoji & Symbols' };
  for (const [tab, title] of Object.entries(pages)) {
    await go(tab, title);
    await shot(tab);
  }
  await go('clipboard', 'Clipboard');
  await w.getByText('Add Application…').scrollIntoViewIfNeeded();
  await w.getByText('Add Application…').click();
  await w.keyboard.type('n');
  await shot('app-picker');
  await w.keyboard.press('Escape');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('clipboard-light');
  await go('general', 'General');
  await shot('general-light');
  // Nothing may be cut off or stand over something else at the smallest size.
  await w.setViewportSize({ width: 652, height: 480 });
  for (const tab of ['general', 'commands', 'window-management', 'file-search', 'emoji', 'snippets']) {
    await call('settings.select', { tab });
    await shot(`small-${tab}`);
    const wide = await w.evaluate(() => {
      const edge = document.querySelector('.settings-card').getBoundingClientRect().right - 8;
      return Math.max(...[...document.querySelectorAll('.settings-controls > *')].map((c) => c.getBoundingClientRect().right - edge));
    });
    if (wide > 0) throw new Error(`${tab} is ${wide} px too wide`);
  }
  await page.bringToFront();
});
