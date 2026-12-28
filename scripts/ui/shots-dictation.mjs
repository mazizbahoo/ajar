// Dictation's panel, its settings and the chat's microphone: node scripts/ui/shots-dictation.mjs <out-dir>
import { join } from 'node:path';
import { shots } from './harness.mjs';

await shots(4901, async ({ call, open, out, home }) => {
  void home;
  const snap = (page, name) => page.screenshot({ path: join(out, `${name}.png`) });
  await call('dev.dictation', { model: 'qwen-0.6b', words: 'Spoken words.', waits: true });
  const panel = await open('dictation', 240, 140);
  await panel.waitForTimeout(500);
  const speak = async (theme) => {
    await call('settings.set', { key: 'appearance', value: theme });
    await call('dev.dictate');
    await panel.waitForSelector('.dictation');
    await call('dev.say');
    await panel.waitForTimeout(300);
    await snap(panel, `dictation-1-listening-${theme}`);
  };
  await speak('dark');
  await call('dev.dictate');
  await panel.waitForSelector('[data-transcribing]');
  await panel.waitForTimeout(700);
  await snap(panel, 'dictation-2-transcribing-dark');
  await call('settings.set', { key: 'dictationEnabled', value: false });
  await panel.waitForFunction(() => !document.querySelector('.dictation'));
  await call('settings.set', { key: 'dictationEnabled', value: true });
  await panel.waitForTimeout(300);
  await speak('light');
  await call('settings.set', { key: 'dictationEnabled', value: false });
  await call('settings.set', { key: 'dictationEnabled', value: true });

  const settings = await open('settings', 900, 1200);
  await settings.waitForTimeout(500);
  await call('settings.select', { tab: 'dictation' });
  for (const theme of ['light', 'dark']) {
    await call('settings.set', { key: 'appearance', value: theme });
    await settings.waitForTimeout(400);
    await snap(settings, `dictation-3-settings-${theme}`);
  }
  await call('settings.set', { key: 'dictationMode', value: 'pushToTalk' });
  await call('settings.set', { key: 'dictationModel', value: 'ultra' });
  await settings.waitForTimeout(400);
  await snap(settings, 'dictation-4-not-installed');
  await call('settings.set', { key: 'dictationModel', value: 'qwen-0.6b' });

  await call('settings.set', { key: 'aiEnabled', value: true });
  const chat = await open('chat', 900, 600);
  await chat.waitForSelector('.composer-microphone');
  await snap(chat, 'dictation-5-chat');
  await chat.click('.composer-microphone');
  await chat.waitForSelector('[data-phase=listening]');
  await call('dev.say');
  await chat.waitForTimeout(400);
  await snap(chat, 'dictation-6-chat-listening');
});
