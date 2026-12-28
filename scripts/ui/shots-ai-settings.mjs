// The AI page and what opens over it, in Chrome: node scripts/ui/shots-ai-settings.mjs <out-dir>
import { createServer } from 'node:http';
import { join } from 'node:path';
import { shots } from './harness.mjs';

const models = ['gpt-5', 'gpt-5-mini', 'claude-sonnet', 'llama3', 'mistral-small', 'qwen3', 'gemma3', 'deepseek-r1', 'phi4', 'glm-4.6'];
/** A provider on this computer that lists its models. */
const provider = createServer((_, res) => res.end(JSON.stringify({ data: models.map((id) => ({ id, name: id })) }))).listen(4895, '127.0.0.1');
const connection = {
  id: '7d1c0b7e-0000-4000-8000-000000000001', name: 'My models', provider: 'openAICompatible', baseURL: 'http://127.0.0.1:4895/v1',
  models: models.slice(0, 9), reasoningModels: ['gpt-5'],
};

try {
  await shots(4894, async ({ call, open, out }) => {
    const set = (key, value) => call('settings.set', { key, value });
    await set('aiEnabled', true);
    await set('aiConnections', [connection]);
    await set('aiLocalAddress', 'http://127.0.0.1:4895/v1');
    await set('mcpEnabled', true);
    const page = await open('settings', 860, 640);
    await page.waitForSelector('.settings-sidebar, .settings nav');
    await page.getByText('AI', { exact: true }).first().click();
    await page.waitForSelector('[data-row="Enable AI"]');
    const snap = async (name) => {
      await page.waitForTimeout(400);
      await page.screenshot({ path: join(out, `${name}.png`) });
    };
    const button = (name) => page.getByRole('button', { name, exact: true });
    const field = (name) => page.getByRole('textbox', { name, exact: true });
    await snap('ai-page');
    for (const [name, row] of [['chat', 'Expand thinking'], ['prompt', 'Send a system prompt'], ['end', 'Add MCP Server']]) {
      await page.locator(`[data-row="${row}"]`).evaluate((el) => el.scrollIntoView({ block: 'center' }));
      await snap(`ai-page-${name}`);
    }
    await button('Manage…').click();
    await page.waitForSelector('.settings-route');
    await snap('ai-providers');
    const route = (name) => page.locator('.settings-route', { hasText: name }).click();
    await route('Local Model');
    await snap('ai-providers-local');
    await route('My models');
    await snap('ai-providers-connection');
    await page.getByRole('radio', { name: 'Models' }).click();
    await snap('ai-providers-models');
    await route('Claude');
    await page.getByRole('radio', { name: 'Advanced' }).click();
    await button('Add Variable').click();
    await page.locator('.settings-field[data-short]').fill('2BAD');
    await page.locator('.settings-field[data-short]').blur();
    await snap('ai-providers-advanced');
    await button('Add API Connection').click();
    await page.waitForSelector('.settings-popup');
    await snap('ai-providers-add');
    await page.getByRole('option', { name: 'OpenAI Compatible', exact: true }).click();
    await page.waitForSelector('[aria-label="Base URL"]');
    await snap('ai-connection-empty');
    await field('Base URL').fill('http://127.0.0.1:4895/v1');
    await page.waitForSelector('.settings-models');
    await page.locator('.settings-models button').first().click();
    await page.waitForTimeout(100);
    await page.locator('.settings-models button').nth(1).click();
    await button('Add Header').click();
    await field('Find a model').fill('g');
    await snap('ai-connection');
    await field('Find a model').evaluate((el) => el.scrollIntoView({ block: 'center' }));
    await snap('ai-connection-models');
    await button('Cancel').click();
    await button('Done').click();
    await button('Add Chat Preset').click();
    await field('Name').fill('Writing Assistant');
    await snap('ai-preset');
    await page.getByRole('button', { name: 'Choose an icon' }).click();
    await snap('ai-preset-icon');
    await page.keyboard.press('Escape');
    await button('Cancel').click();
    await button('Add MCP Server').click();
    await field('Name').fill('Files');
    await snap('ai-server');
    await page.getByRole('radio', { name: 'Command' }).click();
    await snap('ai-server-command');
    await field('Command').fill('npx');
    await field('Arguments').fill('-y @modelcontextprotocol/server-filesystem ~/Desktop');
    await call('settings.set', { key: 'appearance', value: 'light' });
    await snap('ai-server-light');
    await page.getByRole('switch', { name: "Offer this server's tools" }).click();
    await button('Save').click();
    await page.waitForSelector('.editor', { state: 'detached' });
    await snap('ai-page-server-light');
    await button('Manage…').click();
    await route('My models');
    await snap('ai-providers-light');
  });
} finally {
  provider.close();
  provider.closeAllConnections();
}
