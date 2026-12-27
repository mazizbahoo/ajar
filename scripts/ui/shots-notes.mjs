// The notes, typed and clicked as a person would, with the files they leave: node scripts/ui/shots-notes.mjs <out-dir>
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shots } from './harness.mjs';

const TOUR = `# Weekend plan
Pick up the **tickets**, then *walk* to the [market](https://example.com/market).

## Things to bring
- Water
    - and the ~~big~~ small bottle
- Sun cream
1. Lock the door
2. Take the \`spare\` key
- [x] Book the table
- [ ] Call Sam

> Slow is smooth,
>> smooth is fast.

\`\`\`sh
open --all
\`\`\`
---
| Stop | Time |
| --- | --- |
| Pier | 14:30 |
`;

await shots(4884, async ({ call, open, out, data }) => {
  await call('settings.set', { key: 'notesEnabled', value: true });
  await call('dev.start');
  const w = await open('notes', 440, 180);
  const notes = (command, args = {}) =>
    w.evaluate(([c, a]) => fetch(`/invoke/notes/notes.${c}`, { method: 'POST', body: JSON.stringify(a) }), [command, args]);
  const settle = async () => {
    // The window's part: the height the page asks for.
    for (let i = 0; i < 4; i++) {
      await w.waitForTimeout(60);
      const [height, room, fits] = (await w.evaluate(() => document.querySelector('.notes').dataset.fit)).split('/');
      const { width } = w.viewportSize();
      await w.setViewportSize({ width, height: Math.min(860, Math.max(180, fits === 'true' ? +height : 180, +room)) });
    }
  };
  // A window that fits shows all of the note, and a menu always has the room it takes.
  const fits = () =>
    w.evaluate(() => {
      const s = document.querySelector('.note-scroll .scroller');
      const inside = [...document.querySelectorAll('.note-menu')].every((m) => {
        const r = m.getBoundingClientRect();
        return r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight && r.right <= innerWidth;
      });
      return s.scrollHeight <= s.clientHeight + 1 && inside;
    });
  const shot = async (name) => {
    await settle();
    assert.ok(await fits(), `${name} doesn't fit`);
    await w.waitForTimeout(400);
    await w.screenshot({ path: join(out, `notes-${name}.png`), animations: 'disabled' });
  };
  const file = (name) => readFileSync(join(data, 'data', 'Notes', name), 'utf8');
  const saved = async (name, text) => {
    for (let i = 0; i < 40; i++) {
      try {
        if (file(name) === text) return;
      } catch { /* not there yet */ }
      await w.waitForTimeout(50);
    }
    assert.equal(file(name), text);
  };
  const text = w.locator('.note-text');
  const press = async (...keys) => {
    for (const key of keys) {
      await w.keyboard.press(key);
      await w.waitForTimeout(25);
    }
  };
  const only = async (source) => {
    await press('Control+A');
    await w.evaluate((s) => {
      const d = new DataTransfer();
      d.setData('text/plain', s);
      document.querySelector('.note-text').dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }));
    }, source);
  };

  // The dev core answers a command as the launcher would.
  await notes('create');
  await text.waitFor();
  await w.getByText('Start writing…').waitFor({ state: 'attached', timeout: 2000 }).catch(() => {});
  await shot('new');

  // A list goes on by itself, and an empty item ends it.
  await w.keyboard.type('Shopping');
  await press('Enter');
  await w.keyboard.type('- milk');
  await press('Enter');
  await w.keyboard.type('eggs');
  await press('Enter', 'Tab');
  await w.keyboard.type('brown');
  await press('Enter', 'Shift+Tab');
  await saved('Untitled.md', 'Shopping\n- milk\n- eggs\n    - brown\n- ');
  await press('Enter');
  await w.keyboard.type('[] call');
  await saved('Untitled.md', 'Shopping\n- milk\n- eggs\n    - brown\n- [ ] call');
  assert.equal(await w.locator('h1').textContent(), 'Shopping');
  await shot('typed');
  // One undo takes back a whole run of typing.
  await press('Control+Z');
  await saved('Untitled.md', 'Shopping\n- milk\n- eggs\n    - brown\n- [ ] ');
  await press('Control+Shift+Z');
  await saved('Untitled.md', 'Shopping\n- milk\n- eggs\n    - brown\n- [ ] call');
  // The box is what a click on it changes, and the caret stays.
  const box = async (line) => {
    const b = await w.locator('.line').nth(line).boundingBox();
    await w.mouse.click(b.x + 12, b.y + 9);
  };
  await box(4);
  await saved('Untitled.md', 'Shopping\n- milk\n- eggs\n    - brown\n- [ ] call');
  await press('ArrowUp');
  await box(4);
  await saved('Untitled.md', 'Shopping\n- milk\n- eggs\n    - brown\n- [x] call');
  // Backspace after a hidden bullet takes the bullet, a step left crosses it.
  await w.locator('.line').nth(1).click({ position: { x: 24, y: 9 } });
  await press('Home', 'ArrowLeft');
  await w.keyboard.type('!');
  await saved('Untitled.md', 'Shopping!\n- milk\n- eggs\n    - brown\n- [x] call');
  await press('ArrowRight', 'Backspace');
  await saved('Untitled.md', 'Shopping!\nmilk\n- eggs\n    - brown\n- [x] call');
  // The chords, on a word.
  await only('one two');
  await press('Control+Shift+ArrowLeft', 'Control+B');
  await saved('Untitled.md', 'one **two**');
  await press('Control+B', 'Control+I', 'Control+Alt+1');
  await saved('Untitled.md', '# one _two_');
  await press('Control+Alt+0', 'Control+I', 'Control+K');
  await w.waitForTimeout(100);
  await press('Control+Z', 'Control+Shift+9');
  await saved('Untitled.md', '- [ ] one two');
  await press('End', 'Control+Backspace');
  await saved('Untitled.md', '- [ ] one ');
  await press('Control+A', 'Delete');
  await saved('Untitled.md', '');
  // An input method composes in the page itself.
  const ime = await w.context().newCDPSession(w);
  await ime.send('Input.imeSetComposition', { text: 'に', selectionStart: 1, selectionEnd: 1 });
  await ime.send('Input.imeSetComposition', { text: '日本', selectionStart: 2, selectionEnd: 2 });
  await ime.send('Input.insertText', { text: '日本' });
  await w.keyboard.type(' ok');
  await saved('Untitled.md', '日本 ok');

  await only(TOUR);
  await saved('Untitled.md', TOUR);
  await press('Control+Home');
  await shot('tour');
  await press('ArrowDown');
  await shot('caret-in-link-line');
  await notes('bar');
  await w.setViewportSize({ width: 560, height: 700 });
  await shot('bar');
  await w.getByRole('button', { name: 'Heading' }).click();
  await shot('headings');
  await press('Escape');
  // A link opens where it is clicked in the middle.
  await press('Control+End');
  const link = await w.locator('[data-url]').first().boundingBox();
  await w.mouse.click(link.x + link.width / 2, link.y + 8);
  await call('settings.set', { key: 'appearance', value: 'light' });
  await shot('light');
  await call('settings.set', { key: 'background', value: 'solid' });
  await shot('solid');
  await call('settings.set', { key: 'appearance', value: 'dark' });
  // With rendering off the note is its own text, and no key formats it.
  await call('settings.set', { key: 'notesRendersMarkdown', value: false });
  await w.waitForFunction(() => !document.querySelector('.line[data-kind], .note-bar'));
  await press('Control+B');
  await saved('Untitled.md', TOUR);
  await shot('plain');
  await call('settings.set', { key: 'notesRendersMarkdown', value: true });
  await w.waitForSelector('.note-bar');
  await press('Control+F');
  await w.keyboard.type('the');
  await shot('find');
  await press('Escape');

  for (const [name, body] of [['Reading list.md', 'x'], ['Garden.md', 'y']]) writeFileSync(join(data, 'data', 'Notes', name), body);
  await w.setViewportSize({ width: 440, height: 400 });
  // From a note of one line, which is less than the list needs.
  await press('Control+P');
  await w.getByPlaceholder('Search notes…').waitFor();
  await w.getByText('Garden').waitFor();
  await press('ArrowDown');
  await shot('switcher');
  await w.keyboard.type('zzz');
  await w.getByText('No notes found').waitFor();
  await shot('nothing');
  await press('Control+A');
  await w.keyboard.type('garden');
  await w.waitForFunction(() => document.querySelectorAll('.note-row').length === 1);
  await press('Enter');
  await saved('Garden.md', 'y');
  await w.waitForFunction(() => document.querySelector('.note-text')?.textContent === 'y');
  await press('Control+End');
  await w.keyboard.type('es');
  await saved('Garden.md', 'yes');
  await press('Control+P');
  await shot('switcher-over-a-short-note');
  await press('Escape');
  await w.getByRole('button', { name: 'Heading' }).click();
  await shot('headings-over-a-short-note');
  await press('Escape');

  // The keys of the window: a new note, its folder, and one to the Recycle Bin, which asks.
  const sent = [];
  w.on('request', (r) => sent.push(r.url().split('notes.').at(-1)));
  await press('Control+N');
  await w.waitForFunction(() => document.querySelector('.note-text')?.textContent === '');
  await press('Control+O');
  await press('Control+P');
  await w.getByPlaceholder('Search notes…').waitFor();
  await press('Control+Backspace');
  await w.waitForTimeout(200);
  for (const one of ['create', 'folder', 'recycle']) assert.ok(sent.includes(one), `${one} in ${sent}`);
});
