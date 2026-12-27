// The first run's opening, moment by moment: node scripts/ui/shots-intro.mjs <out-dir>
import { join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4887, async ({ open, out, call }) => {
  await call('dev.start');
  const w = await open('intro&x=960&y=300&left=585&top=140&width=750&height=507', 1920, 1080);
  await w.clock.install({ time: 0 });
  await w.clock.pauseAt(1000);
  await w.reload({ waitUntil: 'commit' });
  for (let i = 0; i < 200 && !(await w.evaluate(() => !!document.querySelector('.intro'))); i++) {
    await w.clock.runFor(16);
    await new Promise((done) => setTimeout(done, 20));
  }
  let at = 0;
  for (const moment of [0.6, 1.3, 1.6, 1.7, 1.8, 2, 2.4, 2.8, 3.1, 3.6, 3.9, 4.2]) {
    await w.clock.runFor(Math.round((moment - at) * 1000));
    at = moment;
    await w.evaluate(() => (document.body.style.background = 'linear-gradient(90deg, #7ab, #dca)'));
    await w.screenshot({ path: join(out, `intro-${moment.toFixed(1)}.png`), scale: 'css' });
  }
});
