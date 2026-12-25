// Snippets, their editor and the argument prompt in Chrome: node scripts/ui/shots-snippets.mjs <out-dir>
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shots } from './harness.mjs';

const file = (name, keyword, text, pinned = false) =>
  `---\nname: "${name}"\n${keyword ? `keyword: "${keyword}"\n` : ''}enabled: true\nshow_confirmation: true\n${pinned ? 'pinned: true\n' : ''}---\n${text}`;

await shots(4873, async ({ page, call, shot, press, type, top, open, out, data }) => {
  const folder = join(data, 'data', 'Snippets');
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, 'signature.md'), file('Email signature', '!sig', 'Best regards,\nSam Rivers\n\nSent on {date}', true));
  writeFileSync(join(folder, 'welcome.md'), file('Welcome reply', '!hi', 'Hello {argument name="Name"},\n\nthank you for writing. {cursor}\n\n{argument name="Tone" options="Warmly, Kindly, Best"}'));
  writeFileSync(join(folder, 'quote.md'), file('Quote selection', '!q', '> {selection}'));
  writeFileSync(join(folder, 'stamp.md'), file('Time stamp', '', '{datetime}'));
  await call('settings.set', { key: 'compactMode', value: false });
  const dialog = await open('dialog', 700, 600);
  await call('snippets.enable');
  await dialog.waitForSelector('.dialog');
  await dialog.waitForTimeout(400);
  await dialog.screenshot({ path: join(out, 'snippets-enable.png') });
  await dialog.keyboard.press('Enter');
  await call('dev.show');
  await type('search snippets');
  await top('Search Snippets');
  await press('Enter');
  await top('Email signature');
  await shot('snippets');
  await press('Control+k');
  await shot('snippets-actions');
  await press('Escape');
  await type('zzzz');
  await shot('snippets-empty');
  await type('');
  await press('Backspace');
  await top('Email signature');
  await press('Control+e');
  await page.waitForSelector('.form');
  await shot('snippet-editor');
  await page.locator('.form-menu').click();
  await shot('snippet-placeholders');
  await press('Enter');
  const text = page.locator('.form textarea');
  if (!(await text.inputValue()).includes('{cursor}')) throw new Error('no placeholder went in');
  const at = () => page.evaluate(() => document.activeElement.dataset.field);
  const walked = [];
  for (let i = 0; i < 5; i++) {
    await press('Tab');
    walked.push(await at());
  }
  if (walked.join() !== 'name,keyword,enabled,confirmation,template') throw new Error(`Tab walked ${walked}`);
  await press('Tab');
  await type('Signature');
  await press('Control+Enter');
  await top('Signature');
  await press('Control+n');
  await page.waitForSelector('.form');
  await shot('snippet-new');
  await press('Escape');
  await type('welcome');
  await top('Welcome reply');
  // Copying needs no app in front, and this computer has none.
  await press('Control+Enter');
  await dialog.waitForSelector('.dialog-fields');
  await dialog.waitForTimeout(400);
  await dialog.screenshot({ path: join(out, 'snippet-arguments.png') });
});
