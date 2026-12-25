// Custom commands, their editor and the output window in Chrome: node scripts/ui/shots-commands.mjs <out-dir>
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { shots } from './harness.mjs';

const command = (n, name, text, more = {}) => ({ id: `00000000-0000-4000-8000-00000000000${n}`, name, command: text, ...more });

await shots(4875, async ({ page, call, shot, press, type, top, open, out, home }) => {
  mkdirSync(join(home, 'Projects/ajar'), { recursive: true });
  await call('settings.set', { key: 'compactMode', value: false });
  await call('settings.set', { key: 'customCommandsEnabled', value: true });
  await call('dev.commands', [
    command(1, 'Search Site', 'Start-Process "https://$1/search?q=$2"', { iconSymbol: 'network', arguments: [{ name: 'Site', isOptional: false }, { name: 'Query', isOptional: true }], requiresConfirmation: true }),
    command(2, 'Build Everything', 'npm ci\nnpm run build\nnpm test', { iconSymbol: 'hammer', showsOutput: true, workingDirectory: '~/Projects/ajar', showsInRootSearch: false }),
    command(3, 'Empty Downloads', 'Get-ChildItem ~\\Downloads | Remove-Item -Recurse', { iconSymbol: 'trash' }),
  ]);
  const at = () => page.evaluate(() => document.activeElement.dataset.argument ?? document.activeElement.dataset.field ?? 'search');
  const expect = async (found, wanted) => {
    if (JSON.stringify(await found) !== JSON.stringify(wanted)) throw new Error(`${JSON.stringify(await found)} is not ${JSON.stringify(wanted)}`);
  };
  await call('dev.show');
  await type('search si');
  await top('Search Site');
  await press('Tab');
  await expect(at(), '$1');
  await shot('command-arguments');
  await press('Escape');
  await press('Control+k');
  await shot('command-actions-launcher');
  await press('Escape');
  await type('search custom');
  await top('Search Custom Commands');
  await press('Enter');
  await top('Search Site');
  await shot('commands');
  await press('ArrowDown');
  await press('Control+k');
  await shot('commands-actions');
  await press('Escape');
  await press('Control+e');
  await page.waitForSelector('.form');
  await shot('command-editor');
  const walked = [];
  for (let i = 0; i < 11; i++) {
    await press('Tab');
    walked.push(await at());
  }
  await expect(walked, ['icon', 'command', 'folder', 'choose', 'add', 'root', 'profile', 'confirm', 'told', 'output', 'name']);
  for (let i = 0; i < 5; i++) await press('Tab');
  await press('Enter');
  await expect(at(), 'argument-1');
  await page.keyboard.type('Branch');
  await press('Tab');
  await press(' ');
  await press('Tab');
  await press('Tab');
  await press('Enter');
  await press('Shift+Tab');
  await expect(at(), 'argument-1-remove');
  await shot('command-editor-arguments');
  await press('Enter');
  await expect(at(), 'argument-2');
  await press('Shift+Tab');
  await press('Shift+Tab');
  await press('Shift+Tab');
  await press('Shift+Tab');
  await expect(at(), 'icon');
  await press('Enter');
  await shot('command-icons');
  await press('Escape');
  await press('Escape');
  await press('Escape');

  const output = await open('output', 720, 460);
  const snap = async (name) => {
    await output.waitForTimeout(300);
    await output.screenshot({ path: join(out, `${name}.png`) });
  };
  const esc = '\x1b[';
  await call('dev.runs', { prints: ['> ajar@0.1.0 build\n\n', `${esc}32m✓${esc}0m 214 modules transformed.\n`, 'rendering chunks (1)...\rrendering chunks (9)...', `\rdist/index.html ${esc}2m0.52 kB${esc}0m\n`, `${esc}1;33mwarning${esc}0m 2 chunks are large\n`] });
  await call('dev.show');
  await type('search custom');
  await press('Enter');
  await type('build');
  await top('Build Everything');
  await press('Enter');
  await output.getByText('chunks are large').waitFor({ timeout: 5000 });
  await expect(output.evaluate(() => document.querySelector('pre').textContent.includes('rendering')), false);
  await snap('output-running');
  await output.getByTitle('Stop').click();
  await output.getByText('Stopped').waitFor();
  await output.getByTitle('Copy Output').click();
  await snap('output-stopped');
  await call('dev.runs', { prints: Array.from({ length: 60 }, (_, i) => `line ${i} of a story that goes on\n`).concat("frobnicate : The term 'frobnicate' is not recognized.\n"), status: 127 });
  await output.getByTitle('Run Again').click();
  await output.getByText('status 127').waitFor();
  await expect(output.evaluate(() => { const s = document.querySelector('.output .scroller'); return s.scrollHeight - s.clientHeight - s.scrollTop < 2; }), true);
  await snap('output-failed');
  await call('settings.set', { key: 'appearance', value: 'light' });
  await snap('output-light');
});
