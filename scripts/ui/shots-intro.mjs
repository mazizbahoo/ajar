// The first run's opening, moment by moment: node scripts/ui/shots-intro.mjs <out-dir>
import { join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4887, async ({ open, out, call }) => {
  await call('dev.start');
  const w = await open('intro&x=960&y=300', 1920, 1080);
  await w.waitForFunction(() => document.getAnimations().length >= 9);
  await w.evaluate(() => (document.body.style.background = 'linear-gradient(90deg, #7ab, #dca)'));
  for (const moment of [0.3, 0.6, 0.8, 0.9, 1, 1.15, 1.35, 1.6, 1.75, 1.9, 2.04, 2.25, 2.44]) {
    await w.evaluate((at) => document.getAnimations().forEach((a) => (a.pause(), (a.currentTime = at))), moment * 1000);
    await w.screenshot({ path: join(out, `intro-${moment.toFixed(2)}.png`), scale: 'css' });
  }
});
