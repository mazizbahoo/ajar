// What the palette does with keys, the caret and the pointer, in Chrome: node scripts/ui/check-palette.mjs <out-dir>
import { shots } from './harness.mjs';

await shots(4881, async ({ page, call, press, shot }) => {
  const same = (what, got, expected) => {
    if (JSON.stringify(got) !== JSON.stringify(expected)) throw new Error(`${what}: ${JSON.stringify(got)} instead of ${JSON.stringify(expected)}`);
  };
  const field = () => page.evaluate(() => {
    const f = document.querySelector('.search');
    return { text: f.value, from: f.selectionStart, to: f.selectionEnd, focused: document.activeElement === f };
  });
  const at = (text, from, to = from) => ({ text, from, to, focused: true });
  const rows = () => page.evaluate(() => document.querySelectorAll('.row').length);
  const selected = () => page.evaluate(() => document.querySelector('.row[aria-selected="true"] .row-title')?.textContent);
  const menu = () => page.evaluate(() => !!document.querySelector('.menu:not([data-closing])'));
  const settle = () => page.waitForTimeout(150);
  await call('settings.set', { key: 'compactMode', value: false });
  await call('dev.show');
  await settle();

  // One field for the whole life of the palette, whatever screen is on.
  await page.evaluate(() => (window.first = document.querySelector('.search')));
  await page.keyboard.type('clipboard history');
  await settle();
  await press('Enter');
  await settle();
  same('a fresh screen', await field(), at('', 0));
  await page.keyboard.type('abc');
  await press('Escape');
  await press('Escape');
  await settle();
  same('back to the search that led there', await field(), at('clipboard history', 17));
  same('the same field', await page.evaluate(() => window.first === document.querySelector('.search')), true);

  // The caret belongs to the text: with and without modifiers.
  await press('ArrowLeft');
  same('left', await field(), at('clipboard history', 16));
  await press('Control+ArrowLeft');
  same('a word left', await field(), at('clipboard history', 10));
  await press('Control+Shift+ArrowLeft');
  same('a word selected', await field(), at('clipboard history', 0, 10));
  await press('Control+Alt+f');
  same('the chord for right closes a selection', await field(), at('clipboard history', 10));
  await press('Control+Alt+b');
  same('the chord for left', await field(), at('clipboard history', 9));

  // Several lines pasted become one.
  await press('Control+A');
  await page.evaluate(() => document.execCommand('insertText', false, 'visual\nstudio'));
  await settle();
  same('one line', (await field()).text, 'visual studio');

  // Chords stand for the arrows, and Enter leaves the field as it is.
  await press('Control+A');
  await press('Backspace');
  await settle();
  const first = await selected();
  await press('Control+Alt+n');
  const second = await selected();
  if (first === second) throw new Error(`Ctrl Alt N stays on ${first}`);
  await press('Control+Alt+p');
  same('Ctrl Alt P', await selected(), first);

  // An input method: nothing is searched for and no key is taken until it is done.
  const chrome = await page.context().newCDPSession(page);
  const all = await rows();
  await chrome.send('Input.imeSetComposition', { text: 'zzqq', selectionStart: 4, selectionEnd: 4 });
  await settle();
  same('rows while it composes', await rows(), all);
  same('the prompt hides', await page.evaluate(() => document.querySelector('.search').matches(':placeholder-shown')), false);
  await shot('composing');
  await chrome.send('Input.insertText', { text: 'edge' });
  await settle();
  same('what it wrote is searched for', [(await field()).text, await selected()], ['edge', 'Microsoft Edge']);

  // A keyboard without Latin letters strikes the same chords.
  const strike = (key, code) => page.evaluate(([k, c]) => {
    const e = new KeyboardEvent('keydown', { key: k, code: c, ctrlKey: true, bubbles: true, cancelable: true });
    document.activeElement.dispatchEvent(e);
    return e.defaultPrevented;
  }, [key, code]);
  same('Ctrl K on a Russian keyboard', await strike('л', 'KeyK'), true);
  await settle();
  same('the menu', await menu(), true);
  same('Ctrl V there is left to the field', await strike('м', 'KeyV'), false);

  // The menu has the keyboard, the field under it keeps still, and one press away closes only the menu.
  await page.keyboard.type('quit');
  await settle();
  same('typed into the menu', await page.evaluate(() => [document.querySelector('.menu-search').value, document.querySelector('.search').value]), ['quit', 'edge']);
  const row = await page.locator('.row').last().boundingBox();
  const before = await selected();
  await page.mouse.move(row.x + 40, row.y + 10);
  await page.mouse.down();
  await settle();
  await page.mouse.up();
  await settle();
  same('a press away', [await menu(), await selected(), (await field()).focused], [false, before, true]);

  // One menu at a time.
  await press('Control+K');
  await settle();
  await page.locator('.menu-circle').click({ force: true });
  await settle();
  same('menus open at once', await page.evaluate(() => document.querySelectorAll('.menu:not([data-closing])').length <= 1), true);
  if (await menu()) await press('Escape');

  // Clicking what is no field leaves the caret where it was.
  await page.locator('.bottom-bar').click({ position: { x: 300, y: 10 }, force: true });
  same('focus after a click below', (await field()).focused, true);

  // Coming back soon keeps the search and selects it, so typing starts over.
  await call('settings.set', { key: 'popToRootTimeout', value: 30 });
  await press('Control+W');
  await call('dev.show');
  await settle();
  same('summoned again', await field(), at('edge', 0, 4));
  await page.keyboard.type('p');
  await settle();
  same('typing starts over', await field(), at('p', 1));

  // The pointer is a text cursor over the field alone.
  const cursors = await page.evaluate(() => ['.search', '.header-icon', '.header', '.row'].map((s) => getComputedStyle(document.querySelector(s)).cursor));
  same('pointers', cursors, ['text', 'default', 'default', 'default']);

  // Nor does a click in the results or on the header's icon take the keyboard.
  for (const place of ['.results', '.header-icon', '.panel']) {
    await page.locator(place).first().click({ position: { x: 5, y: 5 }, force: true });
    same(`focus after a click on ${place}`, (await field()).focused, true);
  }
});
