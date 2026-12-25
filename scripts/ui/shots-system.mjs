// System actions, their questions and the volume box in Chrome: node scripts/ui/shots-system.mjs <out-dir>
import { join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4876, async ({ page, call, shot, press, type, top, open, out }) => {
  await call('settings.set', { key: 'compactMode', value: false });
  await call('dev.show');
  await type('system actions');
  await top('Dismiss Notifications');
  await shot('system-actions');
  const dialog = await open('dialog', 420, 380);
  const hud = await open('hud', 600, 228);
  const run = async (name) => {
    await call('dev.show');
    await type(name.toLowerCase());
    await top(name);
    await press('Enter');
  };
  const snap = async (from, selector, name) => {
    await from.waitForSelector(selector);
    await from.waitForTimeout(400);
    await from.screenshot({ path: join(out, `${name}.png`) });
  };
  await run('Set Volume…');
  await snap(dialog, '.dialog', 'dialog-volume');
  await dialog.keyboard.press('ArrowRight');
  await dialog.keyboard.press('Enter');
  await hud.getByText('55%').waitFor();
  await snap(hud, '.volume-hud', 'hud-volume');
  await run('Toggle Mute');
  await hud.getByText('Muted').waitFor();
  await snap(hud, '.volume-hud', 'hud-muted');
  await run('Toggle Microphone Mute');
  await hud.getByText('Microphone Muted').waitFor();
  await snap(hud, '.volume-hud', 'hud-microphone');
  await run('Eject All Disks');
  await hud.getByText('No Disks to Eject').waitFor();
  await snap(hud, '.hud', 'hud-nothing');
  await run('Quit All Applications');
  await snap(dialog, '.dialog', 'dialog-quit-all');
  await dialog.keyboard.press('Escape');
  await dialog.waitForSelector('.dialog', { state: 'detached' });
  await run('Empty Recycle Bin');
  await snap(dialog, '.dialog', 'dialog-empty');
  await dialog.keyboard.press('Enter');
  await hud.getByText('Recycle Bin Emptied').waitFor();
});
