// Settings › Folder Sync in Chrome, off, on, waiting and without its folder: node scripts/ui/shots-sync.mjs <out-dir>
import { mkdirSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4888, async ({ call, open, out, home }) => {
  const w = await open('settings', 900, 700);
  await w.waitForSelector('.settings-card');
  const shot = async (name) => {
    await w.waitForTimeout(350);
    await w.screenshot({ path: join(out, `sync-${name}.png`) });
  };
  const status = (text) => w.locator('.settings-group[data-name="Folder Sync"]').getByText(text).waitFor();
  const shared = join(home, 'OneDrive');
  mkdirSync(shared);
  await call('settings.set', { key: 'notesEnabled', value: true });
  await call('settings.select', { tab: 'folder-sync' });
  await w.locator('.settings-group[data-name="Content"]').waitFor();
  await shot('off');
  await call('dev.choose', { path: shared, programs: [] });
  await w.getByRole('switch', { name: 'Sync with a folder' }).click();
  await w.waitForTimeout(500);
  await call('settings.set', { key: 'folderSyncEnabled', value: true });
  await status(/^Up to date|^Waiting/);
  // Another PC, as its file would lie there.
  const device = { id: 'other', name: 'Kitchen PC', app_version: '0.1.0', appVersion: '0.1.0', lastSeen: Math.floor(Date.now() / 3.6e6) * 3600 };
  const head = { schemaVersion: 1, source: 'device', key: 'other', modifiedAt: Date.now() / 1000 };
  writeFileSync(join(shared, 'Ajar Sync/Items/device.other.item'), `${JSON.stringify(head)}\n${JSON.stringify(device)}`);
  await call('settings.select', { tab: 'general' });
  await call('settings.select', { tab: 'folder-sync' });
  await w.getByText('Kitchen PC').waitFor();
  await status(/^Up to date|^Waiting/);
  await shot('on');
  await w.locator('.settings-page .scroller').evaluate((s) => (s.scrollTop = s.scrollHeight));
  await shot('computers');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('computers-light');
  await w.locator('.settings-page .scroller').evaluate((s) => (s.scrollTop = 0));
  await shot('on-light');
  renameSync(join(shared, 'Ajar Sync'), join(shared, 'gone'));
  await call('settings.set', { key: 'appearance', value: 'dark' });
  await status(/^Can't find the sync folder/);
  await shot('missing');
});
