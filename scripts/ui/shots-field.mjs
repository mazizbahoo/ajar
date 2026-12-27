// The search text keeps its line when a quicklink's fields come and go, at every size: node scripts/ui/shots-field.mjs <out-dir>
import assert from 'node:assert/strict';
import { shots } from './harness.mjs';

await shots(4889, async ({ page, call, type }) => {
  await call('dev.quicklinks', [{ id: '00000000-0000-4000-8000-000000000002', name: 'Mooring', link: 'https://example.com/?q={argument}' }]);
  await call('settings.set', { key: 'quicklinksEnabled', value: true });
  await call('settings.set', { key: 'compactMode', value: false });
  const line = () =>
    page.evaluate(() => {
      const field = document.querySelector('.panel .header input');
      const { top, height } = field.getBoundingClientRect();
      return [top, height, parseFloat(getComputedStyle(field).fontSize)];
    });
  for (const size of ['standard', 'large', 'larger']) {
    await call('settings.set', { key: 'interfaceSize', value: size });
    await type('');
    const empty = await line();
    await type('Moor');
    await page.waitForFunction(() => document.querySelectorAll('.panel .header input').length > 1);
    const beside = await line();
    assert.deepEqual(beside, empty, size);
    assert.ok(empty[1] >= empty[2], `${size}: a line of ${empty[1]} for text of ${empty[2]}`);
    console.log(size, empty);
  }
});
