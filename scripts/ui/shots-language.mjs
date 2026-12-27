// A few screens in one of the languages: AJAR_DEV_LANGUAGE=de node scripts/ui/shots-language.mjs <out-dir>
import { join } from 'node:path';
import { shots } from './harness.mjs';

const language = process.env.AJAR_DEV_LANGUAGE ?? 'de';
await shots(4900 + language.charCodeAt(0), async ({ page, call, open, out, type, press }) => {
  const shot = async (name, w = page) => {
    await w.waitForTimeout(400);
    await w.screenshot({ path: join(out, `${language}-${name}.png`) });
  };
  await call('settings.set', { key: 'compactMode', value: false });
  await call('dev.show');
  await shot('launcher');
  await press('Control+K');
  await shot('actions');
  await press('Escape');
  await type('2 kg');
  await type('calculator history');
  await shot('command');
  const s = await open('settings', 900, 720);
  await shot('settings', s);
  await call('settings.select', { tab: 'window-management' });
  await shot('settings-windows', s);
  await call('settings.select', { tab: 'backup' });
  await shot('settings-backup', s);
  const n = await open('notes', 480, 400);
  await shot('notes', n);
});
