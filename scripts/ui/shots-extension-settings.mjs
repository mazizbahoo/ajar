// The Extensions page and its panels in Chrome: node scripts/ui/shots-extension-settings.mjs <out-dir>
import { join } from 'node:path';
import { writeDemo } from './demo-extension.mjs';
import { shots } from './harness.mjs';

await shots(4891, async ({ call, open, out, data, press }) => {
  writeDemo(join(data, 'data', 'extensions', 'ajar.harbour', 'package'));
  const w = await open('settings', 900, 760);
  const shot = async (name) => {
    await w.waitForTimeout(350);
    await w.screenshot({ path: join(out, `${name}.png`) });
  };
  await call('settings.select', { tab: 'extensions' });
  await w.waitForSelector('[data-name="Installed"]');
  await shot('exts-off');
  await call('settings.set', { key: 'extensionsEnabled', value: true });
  await w.getByText('Harbour', { exact: true }).first().waitFor();
  await shot('exts-on');
  await w.getByRole('button', { name: 'Edit Harbour' }).first().click();
  await w.waitForSelector('.editor[data-kind=panel]');
  await shot('exts-one');
  await w.locator('.settings-field').first().fill('East Bay');
  await shot('exts-one-changed');
  await w.locator('.editor-lines .scroller').evaluate((e) => (e.scrollTop = 1e5));
  await shot('exts-one-end');
  await w.locator('.editor-lines .scroller').evaluate((e) => (e.scrollTop = 0));
  await w.getByRole('button', { name: 'Change…' }).first().click();
  await w.waitForSelector('.settings-symbols');
  await shot('exts-icon');
  await w.keyboard.press('Escape');
  await w.waitForTimeout(200);
  if (await w.locator('.editor[data-kind=panel]').count()) await w.keyboard.press('Escape');
  await w.getByRole('button', { name: 'Search…' }).first().click();
  await w.waitForTimeout(500);
  await shot('exts-store');
});
