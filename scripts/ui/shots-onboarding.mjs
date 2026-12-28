// The guide of the first run, at its own size: node scripts/ui/shots-onboarding.mjs <out-dir>
import { createCipheriv, scryptSync } from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';
import { shots } from './harness.mjs';

/** A made-up Raycast export. */
function sealed(content, passphrase) {
  const [iv, salt] = [Buffer.alloc(16, 0x33), Buffer.alloc(16, 0x22)];
  const header = gzipSync(JSON.stringify({ appVersion: '2.0.5.0', encryption: { iv: iv.toString('hex'), salt: salt.toString('hex') }, schemaVersion: 3 }));
  const cipher = createCipheriv('aes-256-gcm', scryptSync(passphrase, salt, 32, { N: 16384, r: 8, p: 1 }), iv);
  const body = Buffer.concat([cipher.update(gzipSync(JSON.stringify(content))), cipher.final(), cipher.getAuthTag()]);
  const length = Buffer.alloc(4);
  length.writeUInt32LE(header.length);
  return Buffer.concat([Buffer.from('RAYCFG3\n'), length, header, body]);
}

await shots(4883, async ({ call, open, out, home }) => {
  await call('dev.start');
  const w = await open('onboarding', 750, 475);
  const shot = async (name) => {
    await w.waitForTimeout(400);
    await w.screenshot({ path: join(out, `onboarding-${name}.png`) });
  };
  await w.getByRole('heading', { name: 'Welcome to Ajar' }).waitFor();
  await shot('welcome');
  // The opening's jar lands where the logo comes to rest, not where it slides in from.
  const [told] = await Promise.all([w.waitForRequest((r) => r.url().endsWith('/onboarding.drawn')), w.reload()]);
  await w.waitForTimeout(600);
  const rests = await w.evaluate(() => {
    const r = document.querySelector('.onboarding-mark').getBoundingClientRect();
    return [r.x + r.width / 2, r.y + r.height / 2];
  });
  const { x, y } = told.postDataJSON();
  if (Math.hypot(x - rests[0], y - rests[1]) > 0.5) throw new Error(`the jar lands at ${x},${y} and the logo is at ${rests}`);
  await w.keyboard.press('Escape');
  await w.keyboard.press('Enter');
  await w.getByRole('heading', { name: 'Import from Raycast' }).waitFor();
  await shot('import');
  const file = join(home, 'Raycast 2026-12-27.rayconfig');
  writeFileSync(file, sealed({
    settings: { general: { popToRootTimeout: 90 }, commands: [] },
    snippets: { snippets: [{ title: 'Signature', text: 'Sam', keyword: '!sig' }] },
  }, 'open sesame'));
  await call('dev.choose', { path: file });
  await w.getByRole('button', { name: /Choose File/ }).click();
  await w.getByText('Set during export.').waitFor();
  await shot('import-file');
  await w.getByRole('button', { name: /Items to import/ }).click();
  await w.getByRole('checkbox', { name: 'Aliases' }).click();
  await shot('import-items');
  await w.getByRole('button', { name: /Items to import/ }).click();
  await w.locator('.settings-secret input').fill('wrong');
  await w.keyboard.press('Enter');
  await w.getByRole('alert').waitFor();
  await shot('import-refused');
  await w.locator('.settings-secret input').fill('open sesame');
  await w.keyboard.press('Enter');
  await w.locator('.onboarding-report').waitFor();
  await shot('import-done');
  await w.keyboard.press('Enter');
  await w.getByRole('heading', { name: 'Try Your Shortcut' }).waitFor();
  await shot('shortcut');
  await w.keyboard.down('Alt');
  await shot('held');
  await w.keyboard.down('Shift');
  await shot('others-held');
  await w.keyboard.up('Shift');
  await w.keyboard.up('Alt');
  await w.keyboard.press('Control+Alt+Shift+K');
  await w.getByText('Ctrl Alt Shift K').waitFor();
  await shot('new');
  await call('hotkeys.set', { action: 'hotkey.togglePalette' });
  await w.getByText('It’s free on this PC').waitFor();
  await shot('offered');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('offered-light');
  await w.getByRole('button', { name: /^Use/ }).click();
  await w.getByRole('button', { name: 'Back' }).click();
  await shot('import-done-light');
  await w.getByRole('button', { name: 'Remove File' }).click();
  await shot('import-light');
  await w.getByRole('button', { name: 'Back' }).click();
  await w.getByRole('heading', { name: 'Welcome to Ajar' }).waitFor();
  await shot('welcome-light');
});
