// A Quick Action's panel and its settings: node scripts/ui/shots-quick-actions.mjs <out-dir>
import { join } from 'node:path';
import { shots } from './harness.mjs';

const id = '7d1c0b7e-0000-4000-8000-000000000001';
const long = Array.from({ length: 16 }, (_, i) => `- **Point ${i + 1}**: what the reader needs to know of it, in the text's own words and with \`code\` where there was some, long enough to wrap.`).join('\n');

await shots(4897, async ({ page, call, open, out }) => {
  const set = (key, value) => call('settings.set', { key, value });
  await set('aiDisabledRoutes', ['local']);
  await set('aiConnections', [{ id, name: 'Work', provider: 'openRouter', baseURL: 'https://openrouter.ai/api/v1', models: ['anthropic/claude-sonnet', 'openai/gpt'] }]);
  await set('quickActionsEnabled', true);
  await set('quickActionPreviews', { fixGrammar: true, rewrite: true });
  const panel = await open('quickaction', 616, 560);
  await panel.waitForTimeout(500);
  const snap = async (name) => {
    await panel.waitForTimeout(350);
    await panel.screenshot({ path: join(out, `${name}.png`) });
  };
  const run = async (command, text, answer) => {
    await call('dev.selection', { text, answer, connection: id });
    await call('dev.run', { command });
    await panel.waitForFunction(() => document.querySelector('.quickaction') && !document.querySelector('[aria-busy="true"]'));
  };
  const close = async () => {
    await panel.keyboard.press('Escape');
    await panel.waitForFunction(() => !document.querySelector('.quickaction'));
  };
  await run('command:fix-grammar', 'Me and him goes to the libary every day, its the most quiet place their is.', 'He and I go to the library every day; it’s the quietest place there is.');
  await snap('quick-action-diff');
  await close();
  await run('command:summarize', 'text', `The gist of it, first.\n\n${long}`);
  await snap('quick-action-long');
  await panel.mouse.move(300, 250);
  await panel.mouse.wheel(0, 200);
  await snap('quick-action-long-scrolled');
  await close();
  await run('command:translate', 'The cat sat on the mat.', 'Die Katze saß auf der Matte.');
  await snap('quick-action-translate');
  await set('appearance', 'light');
  await snap('quick-action-light');
  await set('background', 'solid');
  await snap('quick-action-light-solid');
  await set('appearance', 'dark');
  await snap('quick-action-dark-solid');
  await close();
  await run('command:rewrite', 'text', ' ');
  await snap('quick-action-failed');
  await set('background', 'followWindows');

  const settings = await open('settings', 860, 640);
  const of = async (name) => {
    await settings.waitForTimeout(350);
    await settings.screenshot({ path: join(out, `${name}.png`) });
  };
  await settings.getByText('Quick Actions', { exact: true }).first().click();
  await of('quick-actions-page');
  await settings.getByRole('button', { name: 'Edit Rewrite' }).click();
  await of('quick-actions-customize');
  await settings.keyboard.press('Escape');
  await settings.getByRole('button', { name: 'Add Quick Action' }).click();
  await settings.getByPlaceholder('Make Concise').fill('Shorter');
  await of('quick-actions-new');
  await settings.getByRole('textbox', { name: 'Instructions' }).fill('Make it shorter.');
  await settings.getByRole('button', { name: 'Save', exact: true }).click();
  await settings.getByText('Same as this PC').scrollIntoViewIfNeeded();
  await of('quick-actions-page-end');
  await settings.getByText('Same as this PC').click();
  await of('quick-actions-languages');
  await page.waitForTimeout(50);
});
