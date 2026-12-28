// Quick AI, the chats of before and AI Chat in Chrome: node scripts/ui/shots-chat.mjs <out-dir>
import { createServer } from 'node:http';
import { join } from 'node:path';
import { shots } from './harness.mjs';

const REPLY = `## Quadratic equations

An equation $ax^2 + bx + c = 0$ has **two roots**, which [this guide](https://example.com/guide) derives by completing the square:

$$
x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}
$$

1. Work out the *discriminant* \\(b^2 - 4ac\\).
2. Take its root, if it isn't negative:
   - one root when it is zero
   - none that are real below that

> For whole numbers, \`Math.sqrt\` is exact up to 2⁵³.

\`\`\`js
// Both roots, or none
export function roots(a, b, c) {
  const d = b ** 2 - 4 * a * c;
  if (d < 0) return [];
  return [-1, 1].map((s) => (-b + s * Math.sqrt(d)) / (2 * a));
}
\`\`\`

| Discriminant | Real roots | Example |
|:--|--:|:-:|
| Positive | 2 | $x^2 - 1$ |
| Zero | 1 | $x^2$ |
| Negative | 0 | $x^2 + 1$ |

- [x] Derive it
- [ ] Try it on your own

---

The rest is on [Example's pages](https://example.org/roots). It costs $5 or $10.`;
const CHOICES = '\n\n```choices\nShow me an example\nWhy is it called quadratic?\n```';

/** A model on this computer, which answers by what it is asked. */
const model = createServer((req, res) => {
  let body = '';
  req.on('data', (d) => (body += d));
  req.on('end', async () => {
    if (req.url.endsWith('/models')) return res.end(JSON.stringify({ data: [{ id: 'gpt-5' }, { id: 'claude-sonnet' }, { id: 'llama3' }] }));
    const { messages } = JSON.parse(body);
    const asked = JSON.stringify(messages.at(-1).content);
    res.writeHead(200, { 'content-type': 'text/event-stream' });
    const say = (delta, more = {}) => res.write(`data: ${JSON.stringify({ choices: [{ delta }], ...more })}\n\n`);
    if (body.includes('Name this conversation')) say({ content: asked.includes('capital') ? 'Capitals of Europe' : 'Quadratic equations' });
    else if (asked.includes('slowly')) {
      say({ content: 'One moment, the formula is\n\n$$\nx = \\frac{a}{b' });
      await new Promise((r) => setTimeout(r, 6000));
    } else if (asked.includes('capital')) say({ content: 'Paris is the capital of France.' });
    else {
      say({ reasoning_content: 'The person asks for the formula. I should derive it, and show it in code.' });
      say({ content: REPLY + CHOICES });
      say({}, { usage: { prompt_tokens: 1840, completion_tokens: 512, total_tokens: 2352 } });
    }
    res.end('data: [DONE]\n\n');
  });
}).listen(4893, '127.0.0.1');

try {
  await shots(4892, async ({ page, call, shot, press, type, open, out }) => {
    const set = (key, value) => call('settings.set', { key, value });
    await set('compactMode', false);
    await call('dev.show');
    await set('aiEnabled', true);
    await set('aiConnections', [{ id: '7d1c0b7e-0000-4000-8000-000000000001', name: 'My models', provider: 'openAICompatible', baseURL: 'http://127.0.0.1:4893/v1', models: ['gpt-5', 'claude-sonnet', 'llama3'], visionModels: ['gpt-5'], reasoningModels: ['gpt-5'] }]);
    await type('');
    await press('Tab');
    await page.waitForSelector('.chat-empty');
    await shot('chat-quick-empty');
    await type('What is the capital of France?');
    await press('Enter');
    await page.waitForSelector('.message > footer >> nth=1');
    await call('palette.key', { key: 'n', ctrl: true, alt: false, shift: false, repeat: false });
    await type('How do I solve a quadratic equation?');
    await press('Enter');
    await page.waitForSelector('.message-sources');
    await shot('chat-quick');
    await page.locator('.transcript .scroller').evaluate((el) => (el.scrollTop = 0));
    await page.locator('.message-thought button').click();
    await page.locator('.message[data-mine]').hover();
    await shot('chat-quick-top');
    await page.locator('.transcript .scroller').evaluate((el) => (el.scrollTop = 420));
    await shot('chat-quick-middle');
    await press('Control+p');
    await shot('chat-models');
    await press('Escape');
    await press('Control+k');
    await shot('chat-actions');
    await press('Escape');
    await press('Control+y');
    await page.waitForSelector('.chat-beside .message');
    await shot('chat-history');
    const chat = await open('chat', 960, 660);
    const snap = async (name) => {
      await chat.waitForTimeout(350);
      await chat.screenshot({ path: join(out, `${name}.png`) });
    };
    await chat.waitForSelector('.chat-row');
    await chat.locator('.chat-row').first().click();
    await chat.waitForSelector('.message-sources');
    await snap('chat-window');
    await chat.locator('.composer-gauge').hover();
    await snap('chat-window-context');
    await chat.mouse.move(400, 300);
    await chat.keyboard.press('Control+f');
    await chat.keyboard.type('ROOT');
    await chat.waitForTimeout(400);
    await snap('chat-window-find');
    await chat.keyboard.press('Escape');
    for (const anchor of ['add', 'model', 'actions']) {
      await chat.locator(`[data-menu="${anchor}"]`).click();
      await chat.waitForSelector('.chat-menu');
      await snap(`chat-window-${anchor}`);
      await chat.keyboard.press('Escape');
      await chat.waitForSelector('.chat-menu', { state: 'detached' });
    }
    await chat.locator('.chat-row').last().click({ button: 'right' });
    await chat.waitForSelector('.chat-menu');
    await snap('chat-window-row');
    await chat.keyboard.press('Escape');
    await chat.waitForSelector('.chat-menu', { state: 'detached' });
    await chat.keyboard.press('Control+n');
    await chat.waitForSelector('.chat-empty');
    await snap('chat-window-empty');
    await chat.locator('textarea').fill('Tell me slowly');
    await chat.keyboard.press('Enter');
    await chat.waitForSelector('[data-pending]');
    await snap('chat-window-streaming');
    await call('settings.set', { key: 'appearance', value: 'light' });
    await chat.locator('.chat-row').nth(1).click();
    await chat.waitForSelector('.message-sources');
    await snap('chat-window-light');
    await shot('chat-history-light');
  });
} finally {
  model.close();
  model.closeAllConnections();
}
