// The camera, on Chrome's test picture: node scripts/ui/shots-camera.mjs <out-dir>
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shots } from './harness.mjs';

const at = (minutes) => new Date(Date.now() + minutes * 60000).toISOString().replace(/[-:]|\.\d+/g, '');

await shots(4900, async ({ call, open, out, home }) => {
  const file = join(home, 'Team.ics');
  const lines = [
    'BEGIN:VCALENDAR',
    'BEGIN:VEVENT',
    'UID:1',
    'SUMMARY:Design Review',
    `DTSTART:${at(4.5)}`,
    `DTEND:${at(50)}`,
    'LOCATION:https://meet.google.com/abc-defg-hij',
    'END:VEVENT',
    'END:VCALENDAR',
    '',
  ];
  writeFileSync(file, lines.join('\r\n'));
  await call('dev.calendar', { path: file });
  const camera = await open('camera', 656, 480);
  await camera.waitForTimeout(500);
  const snap = async (name) => {
    await camera.waitForTimeout(400);
    await camera.screenshot({ path: join(out, `${name}.png`) });
  };
  const plays = () => camera.waitForFunction(() => document.querySelector('video')?.videoWidth > 0);
  await call('dev.run', { command: 'command:open-camera' });
  await plays();
  await snap('camera-1-open');
  await camera.getByText('Switch Camera').click();
  await camera.getByText('Mirror').click();
  await camera.waitForTimeout(500);
  await plays();
  await snap('camera-2-switched');
  await camera.keyboard.press('Enter');
  await camera.waitForFunction(() => !document.querySelector('.camera'));
  await call('settings.set', { key: 'cameraPreview', value: true });
  await call('dev.run', { command: 'command:join-next-meeting' });
  await plays();
  await snap('camera-3-preview');
  await camera.keyboard.press('Escape');
  await camera.waitForFunction(() => !document.querySelector('.camera'));
  await call('settings.set', { key: 'appearance', value: 'light' });
  await camera.evaluate(() => (navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('', 'NotFoundError'))));
  await call('dev.run', { command: 'command:open-camera' });
  await camera.waitForSelector('.camera-says');
  await snap('camera-4-none');
});
