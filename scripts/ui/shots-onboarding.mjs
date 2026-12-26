// The guide of the first run, at its own size: node scripts/ui/shots-onboarding.mjs <out-dir>
import { join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4883, async ({ call, open, out }) => {
  await call('dev.start');
  const w = await open('onboarding', 750, 475);
  const shot = async (name) => {
    await w.waitForTimeout(400);
    await w.screenshot({ path: join(out, `onboarding-${name}.png`) });
  };
  await w.getByRole('heading', { name: 'Welcome to Ajar' }).waitFor();
  await shot('welcome');
  await w.keyboard.press('Escape');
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
  await w.getByRole('heading', { name: 'Welcome to Ajar' }).waitFor();
  await shot('welcome-light');
});
