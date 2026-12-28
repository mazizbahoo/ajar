// Installs real extensions from the real store into the real app on Windows, runs a command of each and writes down what it
// showed: ci-out/extensions/{results.json,results.md,*.png}. An extension that fails is a result, not an error; the run
// itself fails only when the app can't do its part.
import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { chromium } from 'playwright-core';

/** Owner and name in the store, one of its commands, what is typed into it, and what it has to show then. */
const ALL = [
  ['gebeto/translate', 'Translate', 'good morning', /./],
  ['rolandleth/kill-process', 'Kill Process', 'explorer', /explorer/i],
  ['vimtor/wikipedia', 'Search Page', 'lighthouse', /lighthouse/i],
  ['thomas/hacker-news', 'Hacker News', '', /\w/],
  ['jmaeso/uuid-generator', 'View History', '', /./],
  ['DanielSinclair/base64', 'Base64', 'harbour', /aGFyYm91cg==/],
  ['erics118/change-case', 'Change Case', '', /./],
  ['joshuaiz/password-generator', 'Generate Random Password', '', /characters/i],
  ['vimtor/tailwindcss', 'Search Colors', 'amber', /#/],
  ['mrmartineau/search-npm', 'Search Packages', 'react', /react/i],
  ['thomaslombart/can-i-use', 'Search Can I Use', 'grid', /grid/i],
  ['djpowers/devdocs', 'Search Documentations', 'css', /css/i],
  ['Melvynx/qrcode-generator', 'Generate QR Code', '', /./],
  ['gdsmith/jwt-decoder', 'JWT Debugger', '', /./],
  ['koinzhang/ip-geolocation', 'My IP Geolocation', '', /\d+\.\d+\.\d+/],
  ['Kang/myip', 'My IP', '', /\d+\.\d+\.\d+/],
  ['codedbyjordan/markdown-reference', 'Search Markdown Syntax', 'table', /table/i],
  ['Alex_/http-status-codes', 'Search HTTP Status Codes', '404', /not found/i],
  ['ricoberger/gitmoji', 'Gitmoji', 'bug', /bug/i],
  ['daniel-stoneuk/gitignore', 'Gitignore', 'node', /node/i],
  ['pernielsentikaer/dad-jokes', 'Random Dad Joke', '', /\w{3}/],
  ['Sn0wye/lucide-icons', 'Search Icons', 'anchor', /anchor/i],
  ['litomore/simple-icons', 'Search Brand Icons', 'github', /github/i],
  ['1weiho/svgl', 'Search SVG Logos', 'github', /github/i],
  ['marinsokol/phosphor-icons', 'Search Phosphor Icons', 'boat', /boat/i],
  ['pomdtr/tldr', 'Search TLDR Pages', 'tar', /tar/i],
  ['destiner/cheatsheets', 'Show Cheatsheets', 'bash', /bash/i],
  ['maggie/xkcd', 'Explore xkcd Comics', '', /\w{3}/],
  ['destiner/json-format', 'Format JSON', '', /./],
  ['itsmingjie/word-count', 'Count', '', /./],
  ['koinzhang/world-clock', 'Query World Time', 'tokyo', /tokyo/i],
  ['corey_o_neal/emoji-kitchen', 'Search Emoji Kitchen', '', /grinning/i],
  ['allenan/regex-tester', 'Test Regex', '', /./],
  ['thomas/color-picker', 'Organize Colors', '', /./],
  ['thomas/visual-studio-code', 'Search Recent Projects', '', /./],
];
const MOST = 11 * 60000;

const out = resolve('ci-out/extensions');
const data = resolve('ci-out-ext');
rmSync(data, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
mkdirSync(data, { recursive: true });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const begun = Date.now();
const helper = spawn('pwsh', ['-NoProfile', '-File', 'scripts/windows/helper.ps1'], { stdio: ['pipe', 'pipe', 'inherit'] });
const lines = createInterface({ input: helper.stdout })[Symbol.asyncIterator]();
const ask = async (command) => {
  helper.stdin.write(`${command}\n`);
  return (await lines.next()).value;
};
const start = (...args) => spawn(resolve('target/release/ajar.exe'), args, { stdio: ['ignore', 'inherit', 'inherit'], env: { ...process.env, AJAR_DATA: data } });
async function until(what, check, limit = 10000) {
  const from = Date.now();
  while (Date.now() - from < limit) {
    const answer = await check();
    if (answer) return answer;
    await wait(60);
  }
  throw new Error(`${what} never happened`);
}

// Something called node.exe that is no Node stands first, so the app has to notice and get its own.
const fake = resolve('ci-out-ext/no-node');
mkdirSync(fake);
copyFileSync('C:\\Windows\\System32\\hostname.exe', `${fake}\\node.exe`);

const app = start('--background');
let browser;
const failures = [];
const results = { extensions: [] };
const pages = () => browser?.contexts()[0]?.pages() ?? [];
const other = (name) => pages().find((p) => p.url().includes(`view=${name}`));
const page = () => other('palette');
const call = (command, args = {}) => page().evaluate(([command, args]) => window.__TAURI_INTERNALS__.invoke('call', { command, args }), [command, args]);
const set = (key, value) => call('settings.set', { key, value });
const visible = () => page().evaluate(() => !!document.querySelector('.panel[data-visible]'));
const text = (name) => other(name)?.evaluate(() => document.body.innerText).catch(() => '') ?? '';
const shot = (name) => ask(`shot ${out}\\${name}.png`);
async function attach() {
  await until('the palette page', async () => {
    browser ??= await chromium.connectOverCDP('http://127.0.0.1:9222').catch(() => undefined);
    return page() && (await page().$('.panel'));
  }, 40000);
  await call('onboarding.use').catch(() => {});
  await call('onboarding.finish').catch(() => {});
  await call('hotkeys.set', { action: 'hotkey.togglePalette', text: 'alt+space' }).catch(() => {});
}
/** Root search, empty, in front. */
async function root() {
  for (let i = 0; i < 8; i++) {
    if (!(await visible())) await ask('press alt+space');
    await wait(250);
    const place = await page().evaluate(() => {
      const field = document.querySelector('.panel input');
      return field?.placeholder.startsWith('Search for apps') ? field.value : null;
    });
    if (place === '') return;
    if (place !== null) {
      await page().keyboard.press('Control+a');
      await page().keyboard.press('Backspace');
    } else {
      await page().keyboard.press('Escape');
    }
    await wait(150);
  }
  throw new Error('root search never came');
}
async function install(id) {
  start(`raycast://extensions/${id}`);
  const settings = await until('the settings', () => other('settings'), 15000);
  const button = settings.locator('.editor').getByRole('button', { name: /^(Install|Update)$/ });
  const said = async () => (await settings.locator('.editor').innerText().catch(() => '')).replace(/\s+/g, ' ');
  const own = id.split('/')[1];
  await until(`${own} in the store`, async () => {
    const all = await said();
    if (/couldn’t be read|didn’t answer|no internet/.test(all)) throw new Error(all.slice(0, 300));
    return (await button.count()) === 1;
  }, 20000);
  const words = await said();
  await button.click();
  await until('the install', async () => {
    const dialog = await text('dialog');
    if (/couldn’t be installed/.test(dialog)) {
      await other('dialog').getByRole('button').first().click();
      throw new Error(dialog.replace(/\s+/g, ' ').slice(0, 300));
    }
    if (/is made for macOS/.test(dialog)) throw new Error('the store says it is for macOS only');
    return /Installed/.test(await said());
  }, 60000);
  await settings.locator('.editor [data-role=cancel]').click();
  return words;
}
/** Runs it, types, and tells what stands there once nothing loads any more. */
async function run(title, typed, expected) {
  await root();
  await page().keyboard.type(title);
  await until(`${title} on top`, () => page().evaluate((t) => document.querySelector('.row-title')?.textContent === t, title), 5000);
  await page().keyboard.press('Enter');
  // The first command of all waits for Node to come.
  await until('a screen', () => page().$('.extension-progress, .extension-failure, .extension-form'), results.extensions.length ? 15000 : 120000);
  const calm = () => page().evaluate(() => !document.querySelector('.extension-progress[data-on]'));
  await until('the end of the loading', calm, 12000).catch(() => {});
  if (typed) await page().keyboard.type(typed);
  await wait(600);
  await until('the end of the loading', calm, 12000).catch(() => {});
  const look = () => page().evaluate(() => ({
    failed: document.querySelector('.extension-failure')?.innerText.slice(0, 600),
    loading: !!document.querySelector('.extension-progress[data-on]'),
    rows: document.querySelectorAll('.extension-row, .extension-cell').length,
    shows: (document.querySelector('.panel')?.innerText ?? '').replace(/\s+/g, ' ').slice(0, 700),
    fields: [...document.querySelectorAll('.extension-form label, .extension-form input, .extension-form textarea')].length,
  }));
  // What is typed is not proof: only the list below it is.
  const fits = (s) => !s.failed && !s.loading && !/No Results|Failed to|Could not/.test(s.shows) && expected.test(s.shows);
  let seen = await look();
  for (let i = 0; i < 20 && !fits(seen) && !seen.failed; i++) {
    await wait(400);
    seen = await look();
  }
  return { ...seen, works: fits(seen) };
}

try {
  await attach();
  await wait(1500);
  await set('extensionSearchPaths', fake);
  await set('compactMode', false);
  await set('extensionsEnabled', true);
  // The store's own words, to compare our reading of them with.
  for (const [name, url] of [['store-one', 'https://backend.raycast.com/api/v1/extensions/vimtor/wikipedia'], ['store-search', 'https://backend.raycast.com/api/v1/store_listings/search?q=wikipedia&per_page=2']]) {
    const answer = await fetch(url).then(async (r) => `${r.status}\n${await r.text()}`, String);
    writeFileSync(`${out}/${name}.txt`, answer.slice(0, 20000));
  }
  // Whether what the extension asks for is there at all.
  console.log(`svgl.app answers ${await fetch('https://api.svgl.app').then((r) => r.status, String)}`);
  let isFirst = true;
  for (const [id, title, typed, expected] of ALL) {
    if (Date.now() - begun > MOST) break;
    const from = Date.now();
    const result = { id, command: title };
    try {
      const words = await install(id);
      if (isFirst) await shot('settings');
      result.usesMac = /Parts of it use macOS/.test(words);
      result.installMs = Date.now() - from;
      Object.assign(result, await run(title, typed, expected));
      if (isFirst) results.ownNode = existsSync(`${data}\\data\\tools`) ? readdirSync(`${data}\\data\\tools`) : readdirSync(data);
      await page().screenshot({ path: `${out}/${id.split('/')[1]}.png` });
      isFirst = false;
    } catch (e) {
      Object.assign(result, { works: false, error: e.message.split('\n')[0] });
      await shot(`fail-${id.split('/')[1]}`);
    }
    results.extensions.push(result);
    console.log(`${result.works ? 'works' : 'FAILS'} ${id} (${Date.now() - from} ms) ${result.error ?? result.failed ?? result.shows.slice(0, 90)}`);
  }
  await wait(300);
} catch (e) {
  failures.push(e.message);
  console.log(`FAIL ${e.stack}`);
  await shot('fail');
} finally {
  const all = results.extensions;
  results.failures = failures;
  results.seconds = Math.round((Date.now() - begun) / 1000);
  writeFileSync(`${out}/results.json`, JSON.stringify(results, null, 2));
  const cell = (s) => (s ?? '').replace(/[|\n]/g, ' ').slice(0, 160);
  writeFileSync(`${out}/results.md`, ['| Extension | Command | Result | Notes |', '| --- | --- | --- | --- |', ...all.map((r) => `| ${r.id} | ${r.command} | ${r.works ? 'works' : 'fails'} | ${cell(r.error ?? r.failed ?? (r.works ? '' : r.shows))} |`)].join('\n'));
  console.log(`${all.filter((r) => r.works).length} of ${all.length} work, in ${results.seconds} s`);
  if (all.filter((r) => r.works).length < 20) failures.push('fewer than 20 work');
  await browser?.close().catch(() => {});
  const ended = app.exitCode === null && new Promise((done) => app.once('exit', done));
  app.kill();
  await ended;
  helper.stdin.end();
  try {
    rmSync(data, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  } catch (e) {
    console.log(`left behind: ${e.message}`);
  }
}
process.exit(failures.length ? 1 : 0);
