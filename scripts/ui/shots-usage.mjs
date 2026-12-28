// How much of a plan is used, in its panel, on its card and in the settings: node scripts/ui/shots-usage.mjs <out-dir>
import { chmodSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { shots } from './harness.mjs';

const stub = resolve('crates/app/tests/stubs/plan.cjs');
const hours = (n) => Date.now() / 1000 + n * 3600;
const claude = (five, week, opus) => ({
  five_hour: {
    utilization: five,
    resets_at: new Date(hours(2.2) * 1000).toISOString(),
  },
  seven_day: {
    utilization: week,
    resets_at: new Date(hours(70) * 1000).toISOString(),
  },
  ...(opus && {
    seven_day_opus: {
      utilization: opus,
      resets_at: new Date(hours(70) * 1000).toISOString(),
    },
  }),
});
const codex = {
  rateLimits: {
    planType: 'plus',
    primary: { usedPercent: 97, windowDurationMins: 300, resetsAt: hours(0.6) },
    secondary: {
      usedPercent: 34,
      windowDurationMins: 10080,
      resetsAt: hours(100),
    },
  },
  rateLimitResetCredits: {
    availableCount: 2,
    credits: [{ id: 'c', status: 'available', resetType: 'codexRateLimits' }],
  },
};
const slots = (...all) => ({
  slots: all.map(([kind, span]) => ({ kind, span })),
  hidden: false,
  hideTitles: false,
  zones: ['Europe/London', 'Asia/Tokyo', 'America/New_York', 'Asia/Dhaka'],
});

await shots(4896, async ({ page, call, open, out, shot, data }) => {
  const limits = (what) => {
    writeFileSync(join(data, 'next'), JSON.stringify(what));
    renameSync(join(data, 'next'), join(data, 'limits'));
  };
  limits({ claude: claude(83, 41), codex });
  const program = (name) => {
    const path = join(data, name);
    writeFileSync(path, `#!/bin/sh\nexport AS=${name} LIMITS='${join(data, 'limits')}' STUB_LOG='${join(data, 'log')}'\nexec node '${stub}' "$@"\n`);
    chmodSync(path, 0o755);
    return { commandPath: path, environmentNames: [] };
  };
  const set = (key, value) => call('settings.set', { key, value });
  await set('aiInstalledOverrides', {
    claude: program('claude'),
    codex: program('codex'),
  });
  await set('aiInstalledProviders', ['claude', 'codex']);
  await set('compactMode', false);
  await set('aiEnabled', true);
  await set('widgetLayout', slots(['aiUsage', 6], ['chatSessions', 6]));
  await call('dev.show');
  await page.waitForSelector('.widget-usage-gauge');
  await page.waitForTimeout(1500);
  await shot('usage-card-4');
  await set('widgetLayout', slots(['aiUsage', 12]));
  await shot('usage-card-12');
  await set('aiUsageMenuBar', true);
  const panel = await open('flyout', 420, 520);
  await panel.waitForTimeout(500);
  await call('dev.flyout');
  await panel.waitForSelector('.usage-window');
  const snap = async (name) => {
    await panel.waitForTimeout(350);
    await panel.screenshot({ path: join(out, `${name}.png`) });
  };
  await snap('usage-panel');
  await panel.keyboard.press('ArrowDown');
  await panel.keyboard.press('ArrowDown');
  await snap('usage-panel-keys');
  await panel.keyboard.press('Enter');
  await panel.waitForSelector('.flyout-back');
  await snap('usage-panel-follow');
  await panel.keyboard.press('Escape');
  await set('appearance', 'light');
  await snap('usage-panel-light');
  await set('background', 'solid');
  await snap('usage-panel-light-solid');
  await shot('usage-card-light');
  await panel.keyboard.press('Escape');
  await panel.waitForFunction(() => !document.querySelector('.flyout'));
  const settings = await open('settings', 860, 640);
  await settings.getByText('AI', { exact: true }).first().click();
  await settings.getByRole('button', { name: 'Manage…', exact: true }).click();
  await settings.locator('.settings-route', { hasText: 'Codex' }).click();
  await settings.waitForSelector('.settings-meter');
  await settings.waitForTimeout(350);
  await settings.screenshot({ path: join(out, 'usage-settings.png') });
});
