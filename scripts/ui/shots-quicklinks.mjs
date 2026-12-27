// Quicklinks, their editor and the argument fields in Chrome: node scripts/ui/shots-quicklinks.mjs <out-dir>
import { shots } from './harness.mjs';

const link = (n, name, link, more = {}) => ({
  id: `00000000-0000-4000-8000-00000000000${n}`,
  name, link, isEnabled: true, showsInRootSearch: true, createdAt: '2026-01-05T10:20:00Z', ...more,
});

await shots(4874, async ({ page, call, shot, press, type, top }) => {
  await call('settings.set', { key: 'compactMode', value: false });
  await call('settings.set', { key: 'quicklinksEnabled', value: true });
  await call('dev.quicklinks', [
    link(1, 'Search GitHub', 'https://github.com/search?q={argument name="Query"}&type={argument name="Kind" options="code, issues, users"}', { pinnedAt: '2026-01-06T10:20:00Z' }),
    link(2, 'Team notes', 'https://example.com/team/notes/with/a/very/long/path/that/does/not/fit/in/the/list/2026/index.html', { showsInRootSearch: false }),
    link(3, 'Wikipedia', 'https://en.wikipedia.org/w/index.php?search={selection}', { openWithBundleID: 'microsoft edge' }),
  ]);
  const at = () => page.evaluate(() => document.activeElement.dataset.argument ?? document.activeElement.dataset.field ?? 'search');
  const expect = async (found, wanted) => {
    if (JSON.stringify(await found) !== JSON.stringify(wanted)) throw new Error(`${JSON.stringify(await found)} is not ${JSON.stringify(wanted)}`);
  };
  await call('dev.show');
  await type('search g');
  await top('Search GitHub');
  await shot('launcher-arguments');
  await press('ArrowRight');
  await expect(at(), 'Query');
  await press('ArrowRight');
  await expect(at(), 'Kind');
  await shot('launcher-argument-owed');
  await press(' ');
  await shot('launcher-argument-options');
  await press('ArrowDown');
  await press('Enter');
  await expect(at(), 'Kind');
  await press('ArrowLeft');
  await expect(at(), 'Query');
  await page.keyboard.type('ajar');
  await shot('launcher-arguments-filled');
  await press('Escape');
  await expect(at(), 'search');
  // Letters struck right after Tab belong to the field it leads to, however long the way there takes.
  await type('search g');
  await top('Search GitHub');
  await page.keyboard.press('Control+A');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Tab');
  await page.keyboard.type(' low tide');
  await page.waitForTimeout(300);
  await expect(page.evaluate(() => [document.querySelector('.search').value, document.activeElement.value]), ['search g', 'ajar low tide']);
  await press('Escape');
  await type('example.com/docs');
  await top('Open in Browser');
  await shot('open-in-browser');
  await type('search quicklinks');
  await top('Search Quicklinks');
  await press('Enter');
  await top('Search GitHub');
  await shot('quicklinks');
  await press('ArrowDown');
  await press('ArrowDown');
  await press('Control+k');
  await shot('quicklinks-actions');
  await press('Escape');
  await press('Control+e');
  await page.waitForSelector('.form');
  await shot('quicklink-editor');
  const walked = [];
  for (let i = 0; i < 6; i++) {
    await press('Tab');
    walked.push(await at());
  }
  await expect(walked, ['name', 'icon', 'application', 'root', 'pin', 'link']);
  await press('Control+a');
  await page.keyboard.type('example.com/?q=');
  await shot('quicklink-preview');
  await page.locator('.form-menu').click();
  await shot('quicklink-placeholders');
  await press('ArrowDown');
  await press('Enter');
  await expect(page.locator('.form textarea').inputValue(), 'example.com/?q={argument name="Query"}');
  await press('Tab');
  await press('Tab');
  await press('Enter');
  await shot('quicklink-icons');
  await press('ArrowDown');
  await press('Enter');
  await press('Tab');
  await press('ArrowDown');
  await shot('quicklink-apps');
  await press('Escape');
  await press('Control+a');
  await press('Control+Enter');
  await top('Search GitHub');
  await press('Control+n');
  await page.waitForSelector('.form');
  await page.keyboard.type('not a link');
  await shot('quicklink-new');
});
