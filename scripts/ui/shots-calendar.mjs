// Meetings: the card, the schedule, a meeting's page, the form, the tray's panel and the settings: node scripts/ui/shots-calendar.mjs <out-dir>
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shots } from './harness.mjs';

const at = (minutes) => new Date(Date.now() + minutes * 60000).toISOString().replace(/[-:]|\.\d+/g, '');
const event = (uid, title, start, length, ...more) => ['BEGIN:VEVENT', `UID:${uid}`, `SUMMARY:${title}`, `DTSTART:${at(start)}`, `DTEND:${at(start + length)}`, ...more, 'END:VEVENT'].join('\r\n');
const guest = (name, says, role = 'ATTENDEE') => `${role};CN=${name};PARTSTAT=${says}:mailto:${name.split(' ')[0].toLowerCase()}@example.com`;
const calendar = [
  'BEGIN:VCALENDAR',
  'VERSION:2.0',
  'X-WR-CALNAME:Team',
  event(
    '1',
    'Design Review',
    4.5,
    45,
    'LOCATION:https://meet.google.com/abc-defg-hij',
    guest('Ana Lima', 'ACCEPTED', 'ORGANIZER'),
    guest('Ana Lima', 'ACCEPTED'),
    guest('Ben Cho', 'TENTATIVE'),
    guest('Mia Roth', 'NEEDS-ACTION'),
    'DESCRIPTION:Bring the new icons.\\nWe start with the palette.',
  ),
  event('2', 'Weekly Planning', 70, 60, 'LOCATION:https://zoom.us/j/123456789'),
  event('3', 'Lunch with Sam', 150, 60, 'LOCATION:Canteen'),
  event('4', 'Release Check', 1500, 30, 'LOCATION:https://teams.microsoft.com/l/meetup-join/abc'),
  'END:VCALENDAR',
  '',
].join('\r\n');

await shots(4899, async ({ page, call, open, press, shot, out, home }) => {
  const set = (key, value) => call('settings.set', { key, value });
  const file = join(home, 'Team.ics');
  writeFileSync(file, calendar);
  await call('dev.calendar', { path: file });
  await set('compactMode', false);
  await call('dev.show');
  await page.waitForFunction(() => document.body.innerText.includes('Design Review'));
  await shot('calendar-1-root');
  await press('Control+k');
  await shot('calendar-2-actions');
  await press('Escape');
  await call('dev.run', { command: 'command:my-schedule' });
  await shot('calendar-3-schedule');
  await press('Control+i');
  await shot('calendar-4-meeting');
  await call('dev.run', { command: 'command:create-event' });
  await page.keyboard.type('Coffee with Ana');
  await shot('calendar-5-form');
  await set('appearance', 'light');
  await call('dev.run', { command: 'command:my-schedule' });
  await shot('calendar-6-light');
  await set('widgetLayout', {
    slots: [
      { kind: 'agenda', span: 6 },
      { kind: 'notes', span: 6 },
    ],
    hidden: false,
    hideTitles: false,
    zones: ['Europe/London', 'Asia/Tokyo', 'America/New_York', 'Asia/Dhaka'],
  });
  await set('appearance', 'dark');
  await call('dev.show');
  await shot('calendar-7-agenda');
  const flyout = await open('flyout', 360, 420);
  await flyout.waitForTimeout(500);
  await set('calendarMenuBarDisplay', 2);
  await call('dev.flyout', { kind: 'calendar' });
  await flyout.waitForSelector('.flyout');
  await flyout.waitForTimeout(500);
  await flyout.screenshot({ path: join(out, 'calendar-8-tray.png') });
  const settings = await open('settings', 1000, 1500);
  await settings.getByText('Calendar', { exact: true }).first().click();
  await settings.waitForTimeout(400);
  await settings.screenshot({ path: join(out, 'calendar-9-settings.png') });
  await settings.getByText('Add CalDAV Account…').first().click();
  await settings.waitForTimeout(400);
  await settings.screenshot({ path: join(out, 'calendar-10-account.png') });
});
