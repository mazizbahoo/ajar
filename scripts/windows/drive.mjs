// Runs the real app on Windows the way a person would: real key presses, real screen captures.
// Writes screenshots and measurements to ci-out and fails when a step does not happen.
import { AsyncLocalStorage } from 'node:async_hooks';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { chromium } from 'playwright-core';

const out = resolve('ci-out');
const data = resolve('ci-out-data');
mkdirSync(out, { recursive: true });
rmSync(data, { recursive: true, force: true });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = {};
const failures = [];

const helper = spawn('pwsh', ['-NoProfile', '-File', 'scripts/windows/helper.ps1'], { stdio: ['pipe', 'pipe', 'inherit'] });
const lines = createInterface({ input: helper.stdout })[Symbol.asyncIterator]();
/** What the drive waits for right now, for when it never comes. */
let doing = '';
/** A step that was given up must not go on typing into the ones after it. */
const steps = new AsyncLocalStorage();
const goOn = () => {
  if (steps.getStore()?.isOver) throw new Error('given up');
};
async function ask(command) {
  goOn();
  doing = command;
  helper.stdin.write(`${command}\n`);
  const { value } = await lines.next();
  if (value?.startsWith('error ')) throw new Error(`${command}: ${value}`);
  return value;
}
/** The smallest page that says something. */
function pdf(text) {
  const draw = `BT /F 36 Tf 60 700 Td (${text}) Tj ET`;
  const objects = [
    '<</Type/Catalog/Pages 2 0 R>>',
    '<</Type/Pages/Kids[3 0 R]/Count 1>>',
    '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>',
    `<</Length ${draw.length}>>stream\n${draw}\nendstream`,
    '<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>',
  ];
  let body = '%PDF-1.4\n';
  const places = objects.map((o, i) => {
    const at = body.length;
    body += `${i + 1} 0 obj${o}endobj\n`;
    return `${String(at).padStart(10, '0')} 00000 n \n`;
  });
  const table = body.length;
  return `${body}xref\n0 6\n0000000000 65535 f \n${places.join('')}trailer<</Size 6/Root 1 0 R>>\nstartxref\n${table}\n%%EOF`;
}
const shot = async (name) => {
  await wait(450);
  return ask(`shot ${out}\\${name}.png`);
};
async function step(name, run) {
  // Something that never answers must not take the other steps with it.
  let timer;
  const state = { isOver: false };
  const stuck = new Promise((_, no) => {
    timer = setTimeout(() => no(new Error(`stuck at: ${doing}`)), 100000);
  });
  try {
    await Promise.race([steps.run(state, run), stuck]);
    console.log(`ok    ${name}`);
  } catch (e) {
    failures.push(name);
    console.log(`FAIL  ${name}: ${e.message.split('\n').slice(0, 12).join('\n      ')}`);
    const seen = Promise.all([ask(`responds ${app.pid}`), shot(`fail-${failures.length}`), ask('front'), ask('stuck'), ask(`stack ${app.pid}`)]).then(([r, , front, keys, stack]) =>
      console.log(`      ${r}; in front: ${front}; keys still down: ${keys || 'none'}\n      ${stack}`),
    );
    const heard = await Promise.race([seen.then(() => true, () => true), wait(15000)]);
    if (!heard) {
      console.log('      and the helper is silent');
      process.exit(1);
    }
  } finally {
    state.isOver = true;
    clearTimeout(timer);
  }
}
async function until(what, check, limit = 8000) {
  const start = Date.now();
  doing = what;
  for (;;) {
    goOn();
    if (await check()) return Date.now() - start;
    if (Date.now() - start > limit) throw new Error(`${what} never happened`);
    await wait(20);
  }
}
const start = (...args) =>
  spawn(resolve('target/release/ajar.exe'), args, {
    stdio: ['ignore', 'inherit', 'inherit'],
    env: { ...process.env, AJAR_DATA: data },
  });

await ask('animations 1');
const app = start('--background');
// The opening is over before a browser is attached on a slow PC, so it is looked for from the start.
const opening = (async () => {
  for (const begun = Date.now(); Date.now() - begun < 40000; await wait(40)) {
    const pages = await fetch('http://127.0.0.1:9222/json/list').then((r) => r.text(), () => '');
    if (!pages.includes('view=intro')) continue;
    for (const n of [1, 2, 3, 4]) await shot(`00-opening-${n}`);
    return true;
  }
  return false;
})();
let browser;
let why;
let page;
/** Edge may freeze a page nobody sees, and a frozen one answers nothing until it is shown. The app never waits for one. */
async function keepAwake() {
  page.plain = page.evaluate.bind(page);
  for (const name of ['evaluate', '$', '$$']) {
    const plain = page[name].bind(page);
    page[name] = async (...args) => {
      // More than once, for it may freeze again, or the first word may get lost.
      let turns = 0;
      const timer = setInterval(async () => {
        results.thawed = (results.thawed ?? 0) + 1;
        // Nothing else helped: the shortcut shows the page, and so wakes it.
        if (++turns === 3) {
          results.summoned = (results.summoned ?? 0) + 1;
          await ask('press alt+space').catch(() => {});
        }
        const session = await page.context().newCDPSession(page).catch(() => null);
        await session?.send('Page.setWebLifecycleState', { state: 'active' }).catch(() => {});
      }, 3000);
      try {
        return await plain(...args);
      } finally {
        clearInterval(timer);
      }
    };
  }
}
/** Asks once more when no answer comes: a page that froze in between has lost the question. */
async function answer(ask) {
  const asked = ask();
  asked.catch(() => {});
  const said = await Promise.race([asked.then((value) => ({ value })), wait(9000)]);
  if (said) return said.value;
  results.askedAgain = (results.askedAgain ?? 0) + 1;
  return ask();
}
/** A frozen page says nothing, and only a hidden one is ever frozen. */
const visible = async () => {
  const asked = page.plain(() => !!document.querySelector('.panel[data-visible]'));
  asked.catch(() => {});
  const said = await Promise.race([asked.then((value) => ({ value })), wait(6000)]);
  return said?.value ?? false;
};
const call = (command, args = {}) => page.evaluate(([command, args]) => window.__TAURI_INTERNALS__.invoke('call', { command, args }), [command, args]);
const set = (key, value) => answer(() => call('settings.set', { key, value }));
const titles = () => page.evaluate(() => [...document.querySelectorAll('.row-title')].map((e) => e.textContent));

try {
  await step('starts', async () => {
    await until('the palette page', async () => {
      browser ??= await chromium.connectOverCDP('http://127.0.0.1:9222').catch((e) => void (why = e.message));
      page = browser?.contexts()[0]?.pages().find((p) => p.url().includes('view=palette'));
      return page && (await page.$('.panel'));
    }, 40000).catch(async (e) => {
      const pages = await fetch('http://127.0.0.1:9222/json/list').then((r) => r.text(), String);
      throw new Error(`${e.message}; ${why}; ${pages}`.replaceAll('\n', ' '));
    });
    await keepAwake();
    page.on('pageerror', (e) => failures.push(`page error: ${e}`));
  });
  await step('the first start shows the guide, whose shortcut opens the launcher', async () => {
    let guide;
    await until('the guide', async () => {
      guide = browser.contexts()[0].pages().find((p) => p.url().includes('view=onboarding'));
      return guide && (await guide.$('h1'));
    }, 20000);
    // The opening covers the display first; the guide is there all along, unseen.
    if (!(await opening)) throw new Error('the opening never came');
    await until('the guide in front', async () => (await ask('title')) === 'Welcome to Ajar', 15000);
    await until('the end of the opening', async () => !browser.contexts()[0].pages().some((p) => p.url().includes('view=intro')), 10000);
    if (await visible()) throw new Error('the launcher came too');
    await shot('00-guide');
    await ask('press enter');
    await until('the import', () => guide.evaluate(() => document.querySelector('h2')?.textContent === 'Import from Raycast'));
    await shot('00-guide-import');
    await ask('press enter');
    await until('the shortcut', () => guide.evaluate(() => document.querySelectorAll('.onboarding-keys kbd').length === 1));
    await shot('00-guide-shortcut');
    // Another one, then the usual one again, then a try.
    await ask('press ctrl+shift+f8');
    await until('the new shortcut', () => guide.evaluate(() => document.querySelectorAll('.onboarding-keys kbd').length === 3));
    // The guide takes no key alone as a new shortcut: whoever types on would set one unawares.
    await call('hotkeys.set', { action: 'hotkey.togglePalette', text: 'left win' });
    await until('the old one', () => guide.evaluate(() => document.querySelectorAll('.onboarding-keys kbd').length === 1));
    await ask('press win');
    await until('the launcher', visible);
    await wait(700);
    if ((await ask('front')) !== 'ajar') throw new Error(`${await ask('front')} came with it`);
    await until('the guide to go', () => !browser.contexts()[0].pages().some((p) => p.url().includes('view=onboarding')));
    await ask('press win');
    await until('hiding', async () => !(await visible()));
  });
  await step('the Windows key opens the launcher and never Start', async () => {
    if (failures.length) {
      await call('onboarding.use').catch(() => {});
      await call('onboarding.finish').catch(() => {});
      await wait(1000);
    }
    for (let i = 0; i < 3; i++) {
      await ask('press win');
      await until('the launcher', visible);
      // Start takes a moment to come.
      await wait(700);
      if (i === 0) await shot('00-windows-key');
      if ((await ask('front')) !== 'ajar') throw new Error(`${await ask('front')} is in front`);
      await ask('press win');
      await until('hiding', async () => !(await visible()));
      await wait(700);
      const front = await ask('front');
      if (/StartMenu|SearchHost|SearchApp|ShellExperience|^ajar$/i.test(front)) throw new Error(`${front} is in front after it`);
    }
    // With another key it is still Windows' own.
    await ask('press win+d');
    await wait(500);
    if (await visible()) throw new Error('Win+D opened the launcher');
    await ask('press win+d');
    await wait(500);
  });
  // The rest was written for Alt+Space, and for a root search without files in it.
  await call('hotkeys.set', { action: 'hotkey.togglePalette', text: 'alt+space' }).catch((e) => failures.push(`Alt+Space: ${e.message}`));
  await set('fileSearchShowInLauncher', false);
  await set('fileSearchEnabled', false);
  // What failed there must not leave the other steps without their shortcut.
  if (failures.length) await ask('press escape');
  await step('rests hidden', async () => {
    await wait(2500);
    if (await visible()) throw new Error('it showed itself');
    await shot('00-desktop');
  });
  await step('Alt+Space shows the compact bar with the focus', async () => {
    await ask('press alt+space');
    await until('the palette', visible);
    await shot('01-compact');
    if ((await ask('front')) !== 'ajar') throw new Error(`${await ask('front')} has the focus`);
  });
  await step('Alt+Space again hides it', async () => {
    await ask('press alt+space');
    await until('hiding', async () => !(await visible()));
    await wait(300);
    if ((await ask('front')) === 'ajar') throw new Error('it kept the focus');
  });
  await step('warm show is measured', async () => {
    const times = [];
    for (let i = 0; i < 10; i++) {
      // From the key press to the first frame painted with the palette in it.
      const painted = page.evaluate(
        () =>
          new Promise((done) => {
            const look = () => (document.querySelector('.panel[data-visible]') ? requestAnimationFrame(() => done(Date.now())) : requestAnimationFrame(look));
            look();
          }),
      );
      await wait(100);
      const from = Date.now();
      await ask('press alt+space');
      times.push((await painted) - from);
      await wait(350);
      await ask('press alt+space');
      await until('hiding', async () => !(await visible()));
      await wait(250);
    }
    times.sort((a, b) => a - b);
    results.warmShowMs = { median: times[5], worst: times[9], all: times };
  });
  await step('lists real apps with icons', async () => {
    await set('compactMode', false);
    await ask('press alt+space');
    await until('apps', async () => (await titles()).length > 5);
    await until('icons', () => page.$('.file-icon[data-state=ready]'));
    results.apps = await page.evaluate(() => document.querySelectorAll('.file-icon[data-state=ready]').length);
    await shot('02-root-dark');
  });
  await step('finds, opens and learns an app', async () => {
    await page.keyboard.type('notepad');
    await until('Notepad on top', async () => (await titles())[0]?.toLowerCase().includes('notepad'));
    await shot('03-search');
    await page.keyboard.press('Enter');
    await until('Notepad in front', async () => (await ask('front')).toLowerCase() === 'notepad', 15000);
    await shot('04-opened');
  });
  await step('actions menu quits it', async () => {
    await ask('press alt+space');
    await until('the palette', visible);
    await page.keyboard.type('notepad');
    await until('Notepad on top', async () => (await titles())[0]?.toLowerCase().includes('notepad'));
    await page.keyboard.press('Control+K');
    await until('the menu', () => page.$('.menu'));
    await shot('05-actions');
    await page.keyboard.type('quit');
    await wait(150);
    await page.keyboard.press('Enter');
    // The palette is in front itself until it has gone.
    await until('hiding', async () => !(await visible()));
    await until('Notepad gone', async () => (await ask('front')).toLowerCase() !== 'notepad', 6000);
    await wait(300);
  });
  await step('a click elsewhere dismisses it', async () => {
    await ask('press alt+space');
    await until('the palette', visible);
    await wait(300);
    await ask('click 5 300');
    await until('hiding', async () => !(await visible()));
  });
  await step('keystrokes are measured', async () => {
    await ask('press alt+space');
    await until('the palette', visible);
    const times = await page.evaluate(async () => {
      const field = document.querySelector('.search');
      const out = [];
      for (const text of ['s', 'se', 'set', 'sett', 'setti', 'settin', 'setting', 'settings', 'setting', 'settin', 'setti', 'sett', 'set', 'se', 's']) {
        const from = performance.now();
        const changed = new Promise((done) => {
          const o = new MutationObserver(() => (o.disconnect(), done()));
          o.observe(document.querySelector('.panel'), { subtree: true, childList: true, characterData: true, attributes: true });
          setTimeout(done, 200);
        });
        field.value = text;
        field.dispatchEvent(new InputEvent('input', { bubbles: true }));
        await changed;
        out.push(+(performance.now() - from).toFixed(1));
        await new Promise((r) => setTimeout(r, 60));
      }
      return out.sort((a, b) => a - b);
    });
    results.keystrokeMs = { median: times[7], worst: times.at(-1) };
    await page.keyboard.press('Escape');
  });
  const shown = async () => {
    if (!(await visible())) await ask('press alt+space');
    await until('the palette', visible);
    await wait(150);
  };
  const gone = () => until('hiding', async () => !(await visible()));
  const type = async (text) => {
    await shown();
    await page.keyboard.press('Control+A');
    await page.keyboard.type(text);
  };
  const other = (name) => browser.contexts()[0].pages().find((p) => p.url().includes(`view=${name}`));
  const card = () => page.evaluate(() => document.querySelector('.lead-card')?.textContent ?? '');
  await step('a sum is answered, copied and kept', async () => {
    await type('72 kg to lb');
    await until('the card', async () => (await card()).includes('158.7328288 lb'));
    await shot('06-calculator');
    await page.keyboard.press('Enter');
    await until('the copy', async () => (await ask('clipboard')) === '158.7328288 lb');
    await gone();
  });
  await step('money converts with live rates', async () => {
    await type('100 usd to eur');
    await until('the rate', async () => /\d EUR/.test(await card()), 12000);
    results.currencyCard = await card();
    await shot('07-currency');
  });
  await step('the clock follows this PC', async () => {
    await type('time in tokyo');
    await until('the card', async () => (await card()).includes('Tokyo'));
    results.timeCard = await card();
  });
  await step('clearing the history asks first', async () => {
    await type('calculator history');
    await until('the command', async () => (await titles())[0] === 'Calculator History');
    await page.keyboard.press('Enter');
    await until('the history', async () => (await titles())[0] === '72 kg');
    await page.keyboard.press('Control+Alt+Shift+X');
    await until('the dialog', async () => (await other('dialog')?.$('.dialog')) != null);
    await wait(300);
    if ((await ask('front')) !== 'ajar') throw new Error('the dialog has no focus');
    if (!(await visible())) throw new Error('the palette left');
    await shot('08-dialog');
    await ask('press escape');
    await until('the dialog to close', async () => (await other('dialog')?.$('.dialog')) == null);
    if ((await titles())[0] !== '72 kg') throw new Error('Esc cleared it');
    await wait(200);
    await ask('press ctrl+alt+shift+x');
    await until('the dialog again', async () => (await other('dialog')?.$('.dialog')) != null);
    await wait(300);
    await ask('press enter');
    await until('an empty history', async () => (await titles()).length === 0);
    await page.keyboard.press('Escape');
  });
  const history = async () => {
    await type('clipboard history');
    await until('the command', async () => (await titles())[0] === 'Clipboard History');
    await page.keyboard.press('Enter');
    await until('the history', () => page.$('.panel[data-mode=clipboard]'));
  };
  const leave = async () => {
    // From another screen the shortcut goes to root search first, and closes from there.
    for (let i = 0; i < 4 && (await visible()); i++) {
      await ask('press alt+space');
      await wait(400);
    }
    await gone();
  };
  const first = (title) => until(`${title} on top`, async () => (await titles())[0] === title);
  const facts = () => page.evaluate(() => Object.fromEntries([...document.querySelectorAll('.clip-info dl > div')].map((d) => [d.querySelector('dt').textContent, d.querySelector('dd').textContent])));
  const words = async () => {
    await ask('press ctrl+a');
    await ask('press ctrl+c');
    await wait(250);
    return ask('clipboard');
  };
  let notepad;
  await step('copies reach the history and secrets do not', async () => {
    await leave();
    notepad = spawn('notepad.exe', [], { stdio: 'ignore' });
    await until('Notepad in front', async () => (await ask('front')).toLowerCase() === 'notepad', 15000);
    for (const text of ['first copy', 'second copy', '#7c3aed']) {
      await ask(`copy ${text}`);
      await wait(200);
    }
    await ask('copysecret hunter2');
    await wait(400);
    await history();
    await first('#7c3aed');
    const list = await titles();
    if (list.some((t) => t.includes('hunter2'))) throw new Error('a marked secret was kept');
    if (list[1] !== 'second copy' || list[2] !== 'first copy') throw new Error(list.join(' / '));
    await wait(300);
    results.clipFacts = await facts();
    await shot('20-clipboard');
  });
  await step('an entry is pasted into the app behind', async () => {
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await gone();
    await until('Notepad in front', async () => (await ask('front')).toLowerCase() === 'notepad');
    await wait(400);
    const text = await words();
    if (text !== 'second copy') throw new Error(`Notepad holds "${text}"`);
  });
  await step('Alt Enter pastes and keeps the palette', async () => {
    await history();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    await wait(200);
    const wanted = await page.evaluate(() => document.querySelector('.row[aria-selected=true] .row-title').textContent);
    await page.keyboard.press('Alt+Enter');
    await until('the focus to come back', async () => (await ask('front')) === 'ajar');
    await wait(300);
    if (!(await visible())) throw new Error('the palette closed');
    await shot('21-paste-keeping-open');
    await leave();
    const text = await words();
    if (!text.includes(wanted)) throw new Error(`Notepad holds "${text}", not "${wanted}"`);
  });
  await step('a picture is kept, drawn, pasted and read', async () => {
    await ask('copyimage Hello Windows');
    await wait(800);
    await history();
    await first('Image');
    await until('the picture', () => page.$('.clip-still[data-ready]'));
    await until('its size', async () => (await facts()).Dimensions === '640×200');
    await until('its tile', () => page.$('.row .picture:not([hidden])'));
    await shot('22-clipboard-image');
    await page.keyboard.press('Control+Enter');
    await gone();
    await wait(300);
    results.imageFormats = await ask('clipboardkinds');
    if (!/PNG/.test(results.imageFormats) || !/Dib|Bitmap/i.test(results.imageFormats)) throw new Error(results.imageFormats);
    await history();
    await page.keyboard.press('Control+Shift+T');
    await until('the words', async () => /hello windows/i.test(await ask('clipboard')), 15000);
    await shot('23-copied-text');
  });
  await step('a file shows what it is and can be dragged out', async () => {
    const file = resolve('LICENSE');
    await ask(`copyfile ${file}`);
    await wait(400);
    await ask('press win+d');
    await wait(800);
    notepad = spawn('notepad.exe', [], { stdio: 'ignore' });
    await until('Notepad in front', async () => (await ask('front')).toLowerCase() === 'notepad', 15000);
    await wait(500);
    await ask('snap');
    await history();
    await first('LICENSE');
    await until('its size', async () => /KB/.test((await facts()).Size ?? ''));
    results.fileFacts = await facts();
    await shot('24-clipboard-file');
    const from = await page.evaluate(() => {
      const r = document.querySelector('.row').getBoundingClientRect();
      return [(screenX + r.x + 60) * devicePixelRatio, (screenY + r.y + r.height / 2) * devicePixelRatio].map(Math.round);
    });
    await ask(`drag ${from.join(' ')} 60 690`);
    await wait(500);
    await shot('25-dropped');
    // The palette may keep the keyboard until it is gone, so only then is Notepad's title the one in front.
    const stacks = [await ask(`stack ${app.pid}`)];
    await gone();
    stacks.push(await ask(`stack ${app.pid}`));
    await until('the file in Notepad', async () => (results.dropTitle = await ask('title')).includes('LICENSE')).catch(() => {});
    if (!results.dropTitle.includes('LICENSE')) throw new Error(`the window in front is "${results.dropTitle}"\n${stacks.join('\n')}`);
  });
  await step('sequential paste walks back through the copies', async () => {
    await ask('press win+d');
    await wait(800);
    notepad = spawn('notepad.exe', [], { stdio: 'ignore' });
    await until('Notepad in front', async () => (await ask('front')).toLowerCase() === 'notepad', 15000);
    await ask('copy older');
    await wait(200);
    await ask('copy newer');
    await wait(300);
    for (let i = 0; i < 2; i++) {
      await type('paste sequentially');
      await until('the command', async () => (await titles())[0] === 'Paste Sequentially');
      await page.keyboard.press('Enter');
      await gone();
      await wait(700);
    }
    const text = await words();
    if (text !== 'newerolder') throw new Error(`Notepad holds "${text}"`);
  });
  await step('emoji are drawn, found and pasted', async () => {
    await type('search emoji');
    await until('the command', async () => (await titles())[0] === 'Search Emoji & Symbols');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.emoji-cell');
    await shot('09-emoji');
    await page.keyboard.type('flag italy');
    const first = (glyph) => until(glyph, () => page.evaluate((g) => document.querySelector('.emoji-cell > span')?.textContent === g, glyph));
    await first('🇮🇹');
    await shot('09-emoji-flag');
    await page.keyboard.press('Control+a');
    await page.keyboard.type('rocket');
    await first('🚀');
    await page.keyboard.press('Enter');
    await gone();
    await wait(700);
    const text = await words();
    if (!text.endsWith('🚀')) throw new Error(`Notepad holds "${text}"`);
  });
  const holds = async (text) => {
    const now = await words(); // The helper answers in one line.
    if (now !== text.replaceAll('\n', ' ')) throw new Error(`Notepad holds ${JSON.stringify(now)}`);
  };
  const runSnippet = async (name) => {
    await type('search snippets');
    await until('the command', async () => (await titles())[0] === 'Search Snippets');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.panel[data-mode=snippets]');
    await page.keyboard.type(name);
    await first(name);
    await wait(150);
    await shot(`31-snippets-${name.toLowerCase()}`);
    await page.keyboard.press('Enter');
    await gone();
    await wait(1200);
  };
  await step('typed keywords become snippets', async () => {
    const snippet = (keyword, text) => `---\nname: "${keyword.slice(1, 2).toUpperCase()}${keyword.slice(2)}"\nkeyword: "${keyword}"\nenabled: true\nshow_confirmation: true\n---\n${text}`;
    mkdirSync(`${data}/Snippets`, { recursive: true });
    writeFileSync(`${data}/Snippets/short.md`, snippet('!short', 'on my way{cursor}!'));
    writeFileSync(`${data}/Snippets/letter.md`, snippet('!letter', 'Best regards,\nSam ✓ Rivers\nHarbour Road'));
    writeFileSync(`${data}/Snippets/quote.md`, snippet('!quote', '> {selection} / {clipboard}'));
    await set('snippetsEnabled', true);
    await until('Notepad in front', async () => (await ask('front')).toLowerCase() === 'notepad');
    await wait(800);
    await ask('press ctrl+a');
    await ask('type I am !short');
    await wait(900);
    await shot('30-snippet-short');
    await holds('I am on my way!');
    await ask('copy kept safe');
    await wait(300);
    await ask('press ctrl+a');
    await ask('type !letter');
    await wait(1500);
    const kept = await ask('clipboard');
    if (kept !== 'kept safe') throw new Error(`the clipboard holds "${kept}"`);
    await holds('Best regards,\nSam ✓ Rivers\nHarbour Road');
  });
  await step('a snippet is chosen and reads the selection', async () => {
    await ask('press ctrl+a');
    await ask('type tide');
    await ask('copy ebb');
    await ask('press ctrl+a');
    await runSnippet('Quote');
    await holds('> tide / ebb');
  });
  // A model server on this PC, as Ollama is one: it answers what the last question asks for.
  const model = createServer((ask, answer) => {
    if (ask.url.endsWith('/models')) return answer.end(JSON.stringify({ data: [{ id: 'harbour' }] }));
    let body = '';
    ask.on('data', (d) => (body += d));
    ask.on('end', async () => {
      const text = body.includes('teh tide') ? 'the tide is out' : body.includes('French') ? 'la marée est basse' : 'The **tide** turns twice a day.\n\n- high water\n- low water';
      answer.writeHead(200, { 'content-type': 'text/event-stream' });
      for (const content of text.split(/(?<= )/)) {
        answer.write(`data: ${JSON.stringify({ choices: [{ delta: { content } }] })}\n\n`);
        await wait(40);
      }
      answer.end('data: [DONE]\n\n');
    });
  });
  await new Promise((ready) => model.listen(11435, '127.0.0.1', ready));
  model.unref();
  const quick = async (title) => {
    await type(title.toLowerCase());
    await first(title);
    await page.keyboard.press('Enter');
    await gone();
  };
  await step('a Quick Action corrects what is selected in Notepad', async () => {
    await set('aiLocalAddress', 'http://localhost:11435/v1');
    await set('quickActionsEnabled', true);
    await ask('press ctrl+a');
    await ask('type teh tide is out');
    await ask('press ctrl+a');
    await quick('Fix Grammar');
    await wait(3000);
    await shot('32-quick-action-done');
    await holds('the tide is out');
  });
  await step('a Quick Action shows its result first, and Enter puts it in place', async () => {
    await set('quickActionLanguage', 'fr');
    await ask('press ctrl+a');
    await quick('Translate');
    const panel = () => other('quickaction');
    await until('the result', async () => (await panel()?.evaluate(() => document.querySelector('.quickaction-words')?.textContent)) === 'la marée est basse', 15000);
    await wait(500);
    await shot('33-quick-action-panel');
    await ask('press enter');
    await wait(1500);
    await holds('la marée est basse');
  });
  await step('Quick AI answers from a model on this PC, and goes on in the chat window', async () => {
    await set('aiEnabled', true);
    await type('quick ai');
    await first('Quick AI');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.panel[data-mode=ai]');
    await page.keyboard.type('When does the tide turn?');
    await page.keyboard.press('Enter');
    await until('the answer', () => page.evaluate(() => document.querySelector('.panel')?.textContent.includes('low water')), 15000);
    await shot('34-quick-ai');
    await leave();
    await type('ai chat');
    await until('the command', async () => (await titles()).includes('AI Chat'));
    await first('AI Chat');
    await page.keyboard.press('Enter');
    await until('the window', async () => !!(await other('chat')?.$('.composer')), 15000);
    await wait(1200);
    await shot('35-chat-window');
    await ask('press alt+f4');
    await until('the window to go', async () => !other('chat'));
    await set('aiEnabled', false);
    await set('quickActionsEnabled', false);
  });
  const files = resolve('ci-out-files');
  const status = () => call('fileIndex');
  const ready = () => until('the index', async () => (await status()).state === 'ready', 120000);
  const searchFiles = async (text) => {
    await type('search files');
    await until('the command', async () => (await titles())[0] === 'Search Files');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.panel[data-mode=fileSearch]');
    await page.keyboard.type(text);
  };
  await step('the home folder is indexed', async () => {
    await leave();
    const from = Date.now();
    await set('fileSearchEnabled', true);
    await until('the start', async () => (await status()).state !== 'off');
    await ready();
    results.fileIndex = { ms: Date.now() - from, items: (await status()).items };
    if (!results.fileIndex.items) throw new Error('it is empty');
  });
  await step('files are found, looked at and opened', async () => {
    mkdirSync(`${files}/harbour`, { recursive: true });
    writeFileSync(`${files}/harbour/tide notes.txt`, 'High water at noon.\n');
    writeFileSync(`${files}/harbour/tide table.pdf`, pdf('Spring water'));
    copyFileSync('brand/png/logo-512.png', `${files}/harbour/tide chart.png`);
    await set('fileSearchScopes', [files]);
    await until('the new index', async () => (await status()).state === 'ready' && (await status()).items === 4, 30000);
    await searchFiles('tide');
    await until('three files', async () => (await titles()).length === 3);
    const pick = (name) => page.locator('.row', { hasText: name }).click();
    await pick('tide notes');
    await until('the text', () => page.evaluate(() => document.querySelector('.clip-text')?.textContent.includes('High water')));
    results.fileDetails = await facts();
    await shot('25-files-text');
    await pick('tide chart');
    await until('the picture', () => page.$('.clip-still[data-ready]'));
    await shot('26-files-picture');
    await pick('tide table');
    await until('the page', () => page.evaluate(() => document.querySelector('.clip-pages img')?.naturalWidth > 0));
    await shot('27-files-pdf');
    await page.keyboard.press('Control+Y');
    await until('Quick Look', async () => other('quicklook') && (await other('quicklook').$('.quicklook')), 15000);
    const quick = other('quicklook');
    await until('its page', () => quick.evaluate(() => document.querySelector('.clip-pages img')?.naturalWidth > 0));
    await wait(400);
    if (!(await visible())) throw new Error('the palette closed under Quick Look');
    await shot('28-quick-look');
    await ask('press escape');
    await until('Quick Look to close', async () => !(await quick.$('.quicklook')));
    await wait(200);
    if (!(await visible())) throw new Error('the palette closed with Quick Look');
    await pick('tide notes');
    await page.keyboard.press('Enter');
    await gone();
    await until('the file in Notepad', async () => (await ask('title')).startsWith('tide notes'), 15000);
  });
  await step('a file and an app are dragged onto the desktop', async () => {
    const desktop = `${process.env.USERPROFILE}\\Desktop`;
    const drag = async (name, came) => {
      const from = await page.evaluate((name) => {
        const r = [...document.querySelectorAll('.row')].find((row) => row.textContent.includes(name)).getBoundingClientRect();
        return [(screenX + r.x + 60) * devicePixelRatio, (screenY + r.y + r.height / 2) * devicePixelRatio].map(Math.round);
      }, name);
      await ask(`drag ${from.join(' ')} 960 640`);
      await until(`${name} on the desktop`, () => readdirSync(desktop).some((f) => f.startsWith(came)));
    };
    await leave();
    await ask('press win+d');
    await wait(800);
    await searchFiles('tide');
    await until('three files', async () => (await titles()).length === 3);
    await drag('tide notes', 'tide notes');
    if (!existsSync(`${files}/harbour/tide notes.txt`)) throw new Error('it was moved instead of copied');
    await leave();
    await type('calculator');
    await first('Calculator');
    const before = readdirSync(desktop);
    await drag('Calculator', 'Calculator');
    results.draggedApp = readdirSync(desktop).filter((f) => !before.includes(f));
    await shot('26-dragged-out');
    await leave();
  });
  await step('a copied PDF is found by its words and opens in Quick Look', async () => {
    await set('clipboardTextSearchEnabled', true);
    await ask(`copyfile ${files}\\harbour\\tide table.pdf`);
    await wait(500);
    await history();
    await first('tide table.pdf');
    await page.keyboard.press('Control+Y');
    await until('Quick Look', async () => other('quicklook') && (await other('quicklook').$('.quicklook')), 15000);
    await until('its page', () => other('quicklook').evaluate(() => document.querySelector('.clip-pages img')?.naturalWidth > 0));
    await shot('28-quick-look-clipboard');
    await ask('press escape');
    await until('Quick Look to close', async () => !(await other('quicklook').$('.quicklook')));
    await page.keyboard.type('spring water');
    await until('the file by its text', async () => (await titles())[0] === 'tide table.pdf', 20000);
    await leave();
  });
  await step('the disk is followed and the Recycle Bin used', async () => {
    await leave();
    writeFileSync(`${files}/harbour/ebb log.txt`, 'x');
    await wait(1500);
    await searchFiles('ebb');
    await first('ebb log.txt');
    await page.keyboard.press('Control+Alt+X');
    await until('the list to empty', async () => !(await titles()).includes('ebb log.txt'));
    if (existsSync(`${files}/harbour/ebb log.txt`)) throw new Error('the file is still there');
    await shot('29-recycled');
    await leave();
    await set('fileSearchEnabled', false);
    await until('the index file to go', async () => !existsSync(`${data}/FileIndex`), 10000);
  });
  await step('quicklinks open apps, pages and files', async () => {
    await leave();
    await set('quicklinksEnabled', true);
    const create = async (name, link, open) => {
      await type('create quicklink');
      await until('the command', async () => (await titles())[0] === 'Create Quicklink');
      await page.keyboard.press('Enter');
      await page.waitForSelector('.form');
      await page.keyboard.type(link);
      await page.keyboard.press('Tab');
      await page.keyboard.type(name);
      if (open) {
        await page.keyboard.press('Tab');
        await page.keyboard.press('Tab');
        await page.keyboard.press('Enter');
        await page.waitForSelector('.menu');
        await page.keyboard.type(open);
        await wait(200);
        await page.keyboard.press('Enter');
        await until('the app', () => page.evaluate((o) => document.querySelector('.form-choice-title').textContent.includes(o), open));
      }
      await shot(`40-quicklink-${name.toLowerCase()}`);
      await page.keyboard.press('Control+Enter');
      await until('the save', async () => !(await visible()) || !(await page.$('.form')));
    };
    mkdirSync(`${files}/pier`, { recursive: true });
    writeFileSync(`${files}/pier/low tide.txt`, 'Mind the step.');
    writeFileSync(`${files}/pier/mooring.html`, '<title>Mooring</title>A page');
    await create('Pier', `${files}\\pier\\{argument name="What"}.txt`, 'Notepad');
    await type('pier');
    await first('Pier');
    await page.keyboard.press('Tab');
    await page.keyboard.type('low tide');
    await shot('41-quicklink-argument');
    await page.keyboard.press('Enter');
    await until('the note', async () => (await ask('title')).startsWith('low tide'), 15000);
    await create('Mooring', `${files}\\pier`);
    await type('mooring');
    await first('Mooring');
    await page.keyboard.press('Enter');
    await until('Explorer', async () => (await ask('title')).startsWith('pier'), 15000);
    await shot('42-quicklink-folder');
  });
  await step('quicklinks are saved to a file Windows asks about', async () => {
    await type('export quicklinks');
    await until('the command', async () => (await titles())[0] === 'Export Quicklinks');
    await page.keyboard.press('Enter');
    await until('the file window', async () => (await ask('title')) === 'Save As', 15000);
    await wait(500);
    await shot('43-export');
    await ask('press ctrl+a');
    // Pasted, for a layout may have no key for a colon.
    await ask(`copy ${files}\\out.json`);
    await ask('press ctrl+v');
    await ask('press enter');
    await until('the file', async () => existsSync(`${files}/out.json`));
  });
  await step('commands run, ask first and show what they print', async () => {
    await leave();
    await set('customCommandsEnabled', true);
    /** `on` names the options to switch on. */
    const create = async (name, command, on, folder = '') => {
      await type('create custom command');
      await until('the command', async () => (await titles())[0] === 'Create Custom Command');
      await page.keyboard.press('Enter');
      await page.waitForSelector('.form');
      await page.keyboard.type(name);
      await page.fill('[data-field=command]', command);
      await page.fill('[data-field=folder]', folder);
      for (const option of on) await page.check(`[data-field=${option}]`);
    };
    const save = async () => {
      await page.keyboard.press('Control+Enter');
      await until('the save', async () => !(await visible()) || !(await page.$('.form')));
    };
    const run = async (name) => {
      await type(name.toLowerCase());
      await first(name);
      await page.keyboard.press('Enter');
    };
    const written = `${files}/said.txt`;
    await create('Harbour Note', `Set-Content '${files}\\said.txt' "$1 in $PWD"`, ['confirm'], files);
    await page.click('[data-field=add]');
    await until('the argument', () => page.$('[data-field=argument-1]'));
    await page.keyboard.type('Word');
    await shot('50-command-editor');
    await save();
    await type('harbour note');
    await first('Harbour Note');
    await page.keyboard.press('Tab');
    await until('the field', () => page.evaluate(() => document.activeElement?.dataset.argument !== undefined));
    // Would write another file if anything read it as code.
    await page.keyboard.type(`'"; Set-Content '${files}\\bad.txt' x #`);
    await page.keyboard.press('Enter');
    await until('the question', async () => (await ask('title')) === 'Ajar' && browser.contexts()[0].pages().some((p) => p.url().includes('view=dialog')));
    await shot('51-command-question');
    if (existsSync(written)) throw new Error('it ran without a yes');
    await ask('press enter');
    await until('the file', async () => existsSync(written), 15000);
    if (existsSync(`${files}/bad.txt`)) throw new Error('a value ran as code');
    await create('Tide Table', "'one','two' | % { Write-Host -ForegroundColor Green \"$_ é\"; Start-Sleep -Milliseconds 300 }; Start-Sleep 60", ['output']);
    await save();
    await run('Tide Table');
    const output = () => browser.contexts()[0].pages().find((p) => p.url().includes('view=output'));
    await until('the window', async () => (await ask('title')) === 'Command Output' && output(), 15000);
    await until('what it prints', () => output().evaluate(() => document.querySelector('pre')?.textContent.includes('two é')), 20000);
    await shot('52-output-running');
    if (!(await output().$('pre [data-color="2"]'))) throw new Error('no green');
    await output().click('[title=Stop]');
    await until('the end', () => output().evaluate(() => document.querySelector('.output-status').textContent.startsWith('Stopped')), 6000);
    await shot('53-output-stopped');
    await ask('press escape');
    await until('the window to close', async () => !output());
    // Any line can run without being kept.
    await type('whoami /user');
    await until('the fallback', async () => (await titles()).includes('Run Shell Command'));
    await page.click('.row:has-text("Run Shell Command")');
    await until('the answer', async () => output() && output().evaluate(() => document.querySelector('.output-status')?.textContent.startsWith('Finished')), 30000);
    await shot('54-output-line');
    await ask('press escape');
    await until('the window to close', async () => !output());
  });
  await step('a command reads the profile or runs in Python', async () => {
    await leave();
    const profile = execFileSync('powershell', ['-NoProfile', '-Command', '$PROFILE.CurrentUserAllHosts'], { encoding: 'utf8' }).trim();
    const before = existsSync(profile) ? readFileSync(profile) : null;
    mkdirSync(dirname(profile), { recursive: true });
    writeFileSync(profile, "$env:HARBOUR = 'from the profile'\n");
    const keep = async (name, command, options) => {
      await type('create custom command');
      await first('Create Custom Command');
      await page.keyboard.press('Enter');
      await page.waitForSelector('.form');
      await page.keyboard.type(name);
      await page.fill('[data-field=command]', command);
      for (const option of options) await page.check(`[data-field=${option}]`);
      await page.keyboard.press('Control+Enter');
      await until('the save', async () => !(await visible()) || !(await page.$('.form')));
      await type(name.toLowerCase());
      await first(name);
      await page.keyboard.press('Enter');
    };
    const says = (file, words) => until(words, async () => existsSync(`${files}/${file}`) && readFileSync(`${files}/${file}`, 'utf8').includes(words), 20000);
    try {
      await keep('Plain Shell', `Set-Content '${files}\\plain.txt' "[$env:HARBOUR]"`, []);
      await says('plain.txt', '[]');
      await keep('Own Shell', `Set-Content '${files}\\own.txt' "[$env:HARBOUR]"`, ['profile']);
      await says('own.txt', '[from the profile]');
      await keep('Python Script', `#!/usr/bin/env python\nimport sys\nopen(r'${files}\\python.txt', 'w').write('Python ' + str(sys.version_info[0]))`, []);
      await says('python.txt', 'Python 3');
    } finally {
      if (before) writeFileSync(profile, before);
      else rmSync(profile, { force: true });
    }
  });
  await step('system actions ask, act and tell', async () => {
    await leave();
    const run = async (name) => {
      await type(name.toLowerCase());
      await first(name);
      await page.keyboard.press('Enter');
      await gone();
    };
    const said = () => other('hud')?.evaluate(() => document.querySelector('.hud, .volume-hud')?.textContent);
    const says = async (words, limit) => {
      await until(`"${words}"`, async () => (await said()) === words, limit).catch(async (e) => {
        throw new Error(`${e.message}, but "${await said()}"`);
      });
    };
    const question = async () => {
      await until('the question', async () => other('dialog') && (await other('dialog').$('.dialog')) && (await ask('front')) === 'ajar');
      await wait(300);
      return other('dialog').evaluate(() => document.querySelector('.dialog').textContent);
    };
    await run('Toggle System Appearance');
    await until('the word', async () => /^(Dark|Light) Appearance$/.test((await said()) ?? '')).catch(async (e) => {
      const pages = browser.contexts()[0].pages();
      const all = pages.map(async (p) => `${p.url()}: ${await p.evaluate(() => document.body?.innerText).catch((x) => x.message)}`);
      throw new Error(`${e.message}\n${(await Promise.all(all)).join('\n')}`);
    });
    await shot('60-appearance');
    await run('Toggle System Appearance');
    await wait(1000);
    await run('Toggle Hidden Files');
    await until('the word', async () => /^Hidden Files (Shown|Hidden)$/.test((await said()) ?? ''));
    await run('Toggle Hidden Files');
    await wait(500);
    // What this machine has no part for is told in a dialog; what it has shows the volume.
    await run('Turn Volume Up');
    await until('an answer', async () => /%|Muted/.test((await said()) ?? '') || (await other('dialog')?.$('.dialog')));
    results.volume = (await other('dialog')?.$('.dialog')) ? await question() : await said();
    await shot('61-volume');
    if (await other('dialog')?.$('.dialog')) await ask('press escape');
    await wait(400);
    await run('Toggle Bluetooth');
    results.bluetooth = await question();
    await shot('62-bluetooth');
    await ask('press escape');
    await wait(400);
    await run('Eject All Disks');
    await until('an answer', async () => /Disk/.test((await said()) ?? '') || (await other('dialog')?.$('.dialog')), 15000);
    results.eject = (await other('dialog')?.$('.dialog')) ? await question() : await said();
    if (await other('dialog')?.$('.dialog')) await ask('press escape');
    await run('Restart');
    if (!(await question()).startsWith('Restart your PC?')) throw new Error(await question());
    await shot('63-restart');
    await ask('press escape');
    await run('Quit All Applications');
    results.quitAll = await question();
    await ask('press escape');
    await wait(400);
    await run('Hide All Apps Except Frontmost');
    await wait(1200);
    await shot('64-others-hidden');
    await run('Unhide All Hidden Apps');
    await says('All Apps Unhidden');
    await shot('65-all-back');
    await run('Open Recycle Bin');
    await until('the Recycle Bin', async () => (await ask('title')).startsWith('Recycle Bin'), 15000);
    await run('Show Desktop');
    await until('the desktop', async () => !(await ask('title')).startsWith('Recycle Bin'));
    await wait(800);
    await shot('66-desktop');
    await run('Show Desktop');
    await wait(800);
    if ((await ask('title')).startsWith('Recycle Bin')) await ask('press alt+f4');
    await wait(400);
    await run('Dismiss Notifications');
    await until('an answer', async () => /Notifications/.test((await said()) ?? '') || (await other('dialog')?.$('.dialog')), 15000);
    results.notifications = (await other('dialog')?.$('.dialog')) ? await question() : await said();
    if (await other('dialog')?.$('.dialog')) await ask('press escape');
  });
  const looks = [
    ['followWindows', 1, 'translucent'],
    ['followWindows', 0, 'solid'],
    ['translucent', 1, 'translucent'],
    ['translucent', 0, 'translucent'],
    ['solid', 1, 'solid'],
    ['solid', 0, 'solid'],
  ];
  for (const appearance of ['dark', 'light']) {
    for (const [background, transparency, expected] of looks) {
      await step(`${appearance}, background ${background}, transparency ${transparency ? 'on' : 'off'}`, async () => {
        await set('appearance', appearance);
        await set('background', background);
        await ask(`transparency ${transparency}`);
        // Nothing restarts: the open palette follows Windows by itself.
        await until(`the ${expected} look`, () => page.evaluate((e) => document.documentElement.dataset.background === e, expected), 5000);
        if (!(await visible())) await ask('press alt+space');
        await until('the palette', visible);
        await shot(`10-${appearance}-${background}-${transparency ? 'on' : 'off'}`);
      });
    }
  }
  await step('a second start shows the running one', async () => {
    await ask('transparency 1');
    if (await visible()) await ask('press alt+space');
    await until('hiding', async () => !(await visible()));
    const second = start();
    await until('the palette', visible, 10000);
    await until('the second to leave', () => second.exitCode !== null, 5000);
  });
  await step('shortcuts of one\'s own open screens and apps', async () => {
    const bind = (action, text) => call('hotkeys.set', { action, text });
    const bound = async (action, text) => {
      const { owner } = await bind(action, text);
      if (owner) throw new Error(`${text} belongs to ${owner}`);
    };
    await leave();
    // Nothing of the runner's may be in the way of what is measured here.
    await bound('hotkey.command:search-emoji', 'ctrl+alt+shift+e');
    await ask('press ctrl+alt+shift+e');
    await until('the emoji', () => page.$('.panel[data-mode=emoji]'));
    if ((await ask('front')) !== 'ajar') throw new Error('it has no focus');
    await ask('press ctrl+alt+shift+e');
    await gone();
    await bound('hotkey.command:search-emoji', 'double-tap right ctrl');
    await wait(200);
    // Windows may take a slow PC's hook away; how often it had to be tried is told.
    for (results.tapTries = 1; ; results.tapTries++) {
      await ask('press rctrl rctrl');
      const came = await until('the emoji by two taps', visible, 3000).catch((e) => e);
      if (!(came instanceof Error)) break;
      if (results.tapTries === 3) throw came;
    }
    await wait(300);
    if ((await ask('front')) !== 'ajar') throw new Error('after two taps it has no focus');
    await leave();
    await bound('hotkey.command:search-emoji');
    // What Windows keeps for itself is refused with a reason.
    results.hotkeyOwner = (await bind('hotkey.command:search-emoji', 'win+d')).owner;
    if (!results.hotkeyOwner) throw new Error('Win D was given away');
  });
  await step('a held Caps Lock is the Hyper Key, and a tap of it is Escape', async () => {
    await leave();
    await set('hyperKeyPhysicalKey', 'capsLock');
    await set('hyperKeyQuickPress', 'escape');
    await wait(500);
    const { owner } = await call('hotkeys.set', { action: 'hotkey.command:search-emoji', text: 'ctrl+alt+shift+win+e' });
    if (owner) throw new Error(`it belongs to ${owner}`);
    await ask('press capslock+e');
    await until('the emoji', () => page.$('.panel[data-mode=emoji]'));
    await wait(300);
    await ask('press capslock');
    await until('a step back by the tap', async () => !(await visible()) || !(await page.$('.panel[data-mode=emoji]')));
    if ((await ask('capslock')) !== 'False') throw new Error('Caps Lock itself went on');
    await leave();
    await call('hotkeys.set', { action: 'hotkey.command:search-emoji' });
    await set('hyperKeyPhysicalKey', 'none');
  });
  await step('a command goes to the next desktop and back', async () => {
    await leave();
    await set('windowManagementEnabled', true);
    const go = async (title) => {
      await type(title.toLowerCase());
      await first(title);
      await page.keyboard.press('Enter');
      await gone();
    };
    await ask('press ctrl+win+d');
    await until('a second desktop', async () => (await ask('desktops')) === '2 1');
    await go('Switch to Previous Desktop');
    await until('the first', async () => (await ask('desktops')) === '2 0');
    await go('Switch to Next Desktop');
    await until('the second', async () => (await ask('desktops')) === '2 1');
    await ask('press ctrl+win+f4');
    await until('one desktop', async () => (await ask('desktops')).startsWith('1 '));
  });
  await step('windows are halved, maximized, covered and put back', async () => {
    await leave();
    await set('windowManagementEnabled', true);
    notepad = spawn('notepad.exe', [], { stdio: 'ignore' });
    await until('notepad', async () => /notepad/i.test(await ask('front')));
    await wait(700);
    const now = async () => JSON.parse(await ask('frame'));
    const first = await now();
    const [ax, ay, aw, ah] = first.area;
    const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= 1);
    const lands = async (what, frame, check = () => true) => {
      let seen;
      await until(what, async () => near((seen = await now()).frame, frame) && check(seen)).catch(() => {
        throw new Error(`${what}: ${JSON.stringify(seen)} instead of ${frame}`);
      });
    };
    const bind = async (command, text) => {
      const { owner } = await call('hotkeys.set', { action: `hotkey.windowCommand.${command}`, text });
      if (owner) throw new Error(`${text} belongs to ${owner}`);
      await wait(150);
    };
    let last;
    const press = async (command) => {
      if (last) await call('hotkeys.set', { action: `hotkey.windowCommand.${last}` });
      last = command;
      await bind(command, 'ctrl+alt+shift+n');
      await ask('press ctrl+alt+shift+n');
    };
    await press('left-half');
    await lands('the left half', [ax, ay, Math.round(aw / 2), ah]);
    await shot('70-left-half');
    await press('maximize');
    await until('a maximized window', async () => (await now()).zoomed);
    await press('right-half');
    await lands('the right half', [ax + Math.round(aw / 2), ay, aw - Math.round(aw / 2), ah], (w) => !w.zoomed);
    await press('toggle-fullscreen');
    await lands('fullscreen', first.display);
    await shot('71-fullscreen');
    await press('toggle-fullscreen');
    await lands('the right half again', [ax + Math.round(aw / 2), ay, aw - Math.round(aw / 2), ah]);
    await press('restore');
    await lands('where it was', first.frame);
    // From a row the palette has to give the focus back too.
    await ask('press alt+space');
    await until('the palette', visible);
    await ask('type Bottom Half');
    await until('the row', () => page.evaluate(() => /Bottom Half/.test(document.querySelector('.row[aria-selected="true"]')?.textContent ?? '')));
    await shot('72-window-commands');
    await ask('press enter');
    await until('the bottom half', async () => {
      const w = await now();
      return /notepad/i.test(await ask('front')) && near(w.frame, [ax, ay + Math.round(ah / 2), aw, ah - Math.round(ah / 2)]);
    });
    await call('hotkeys.set', { action: 'hotkey.windowCommand.restore' });
  });
  await step('a menu item is found and pressed, and windows are switched', async () => {
    await leave();
    await set('navigationEnabled', true);
    await ask('press alt+space');
    await until('the palette', visible);
    await ask('type Search Menu');
    await first('Search Menu Bar Items');
    await ask('press enter');
    await until('the menus', () => page.$('.row[data-style=menu]'));
    await wait(300);
    await shot('76-menus');
    results.menus = (await titles()).slice(0, 30);
    await ask('type about');
    await first('About Notepad');
    await ask('press enter');
    await until('the about box', async () => (await ask('title')) === 'About Notepad');
    await ask('press escape');
    await until('notepad again', async () => /Notepad$/.test(await ask('title')) && !/^About/.test(await ask('title')));
    const { owner } = await call('hotkeys.set', { action: 'hotkey.command:switch-windows', text: 'ctrl+alt+shift+n' });
    if (owner) throw new Error(`the switcher's shortcut belongs to ${owner}`);
    await wait(200);
    await ask('press ctrl+alt+shift+n');
    await until('the windows', async () => (await page.$$('.row[data-style=window]')).length > 1);
    await wait(300);
    results.windows = await page.evaluate(() => [...document.querySelectorAll('.row')].map((r) => r.innerText.replace(/\n+/g, ' | ')));
    await shot('77-switcher');
    await ask('press ctrl+alt+shift+n');
    // Let go right after the second press, that press switches.
    await gone();
    results.switchedTo = await ask('title');
    await call('hotkeys.set', { action: 'hotkey.command:switch-windows' });
  });
  await step('the palette is dragged, remembered and put back home', async () => {
    await leave();
    await set('paletteDraggable', true);
    const open = async () => {
      await ask('press alt+space');
      await until('the palette', visible);
      await wait(400);
      return JSON.parse(await ask('frame')).frame;
    };
    const near = (a, b) => Math.abs(a[0] - b[0]) <= 1 && Math.abs(a[1] - b[1]) <= 1;
    const [x, y, w] = await open();
    const grip = await page.evaluate(() => {
      const b = document.querySelector('.header-icon').getBoundingClientRect();
      return [(b.x + b.width / 2) * devicePixelRatio, (b.y + b.height / 2) * devicePixelRatio];
    });
    const hold = () => ask(`hold ${Math.round(x + grip[0])} ${Math.round(y + grip[1])}`);
    await hold();
    await ask('move -30 90');
    await wait(400);
    await shot('81-guides');
    await ask('move -100 40');
    await ask('letgo');
    await wait(400);
    const dropped = JSON.parse(await ask('frame')).frame;
    if (!near(dropped, [x - 130, y + 130])) throw new Error(`dropped at ${dropped} from ${[x, y, w]}`);
    await leave();
    const again = await open();
    if (!near(again, dropped)) throw new Error(`it came back at ${again}, not ${dropped}`);
    await ask(`hold ${Math.round(again[0] + grip[0])} ${Math.round(again[1] + grip[1])}`);
    await ask('move 126 -126');
    await shot('82-guides-home');
    await ask('letgo');
    await wait(400);
    await leave();
    const home = await open();
    if (!near(home, [x, y])) throw new Error(`home is ${home}, not ${[x, y]}`);
    await leave();
    await set('paletteDraggable', false);
  });
  await step('settings opens, records a shortcut, turns its switches and closes', async () => {
    await leave();
    await type('ajar settings');
    await first('Ajar Settings');
    await page.keyboard.press('Enter');
    const settings = () => other('settings');
    await until('the window', async () => (await ask('title')) === 'Settings' && (await settings()?.$('.settings-card')), 15000);
    await wait(800);
    await shot('90-settings');
    const w = settings();
    const go = async (title) => {
      await w.click(`.settings-tab:has-text("${title}")`);
      await until(title, () => w.evaluate((t) => document.querySelector('.settings-detail h1')?.textContent === t, title));
    };
    const row = (title) => w.locator('.settings-line', { has: w.locator('.settings-name', { hasText: new RegExp(`^${title}$`) }) });
    // Windows' own list of what starts with it, and our icon.
    const starts = () => ask('startup');
    await row('Launch at login').locator('[role=switch]').click();
    await until('the entry', async () => /ajar\.exe" --background/i.test(await starts()));
    await row('Launch at login').locator('[role=switch]').click();
    await until('the entry to go', async () => (await starts()) === '');
    await row('Show in system tray').locator('[role=switch]').click();
    await wait(300);
    await row('Show in system tray').locator('[role=switch]').click();
    results.layouts = await call('settings.focused').then(() => w.evaluate(() => document.querySelector('[data-row="Auto-switch input source"] .settings-pick')?.textContent ?? 'one layout'));
    await go('Applications');
    await wait(1200);
    await shot('91-settings-applications');
    await go('Clipboard');
    const field = row('Clipboard History').locator('.settings-recorder-field');
    await field.click();
    await until('the callout', () => w.$('.settings-callout'));
    await shot('92-settings-recording');
    await ask('press ctrl+shift+f8');
    await until('the caps', async () => (await field.locator('kbd').allTextContents()).join('+') === 'Ctrl+Shift+F8');
    if (await visible()) throw new Error('the shortcut ran while it was recorded');
    await ask('press ctrl+shift+f8');
    await until('the palette', visible);
    await leave();
    await w.bringToFront();
    await call('hotkeys.set', { action: 'hotkey.command:clipboard-history' });
    await go('Window Management');
    await shot('93-settings-windows');
    if ((await ask('title')) !== 'Settings') throw new Error('Settings is not in front again');
    await ask('press alt+f4');
    await until('the window to go', async () => !settings());
  });
  await step('a note is made, typed, saved, found and put away', async () => {
    await set('notesEnabled', true);
    await leave();
    const before = await ask('title');
    await type('create note');
    await first('Create Note');
    await page.keyboard.press('Enter');
    const notes = () => other('notes');
    await until('the window', async () => (await ask('front')) === 'ajar' && !!(await notes()?.$('.note-text')), 15000);
    await wait(800);
    const frame = async () => JSON.parse(await ask('frame')).frame;
    const low = await frame();
    await shot('94-note-new');
    await ask('type Harbour list');
    await ask('press enter');
    await ask('type - ropes');
    for (let i = 0; i < 6; i++) await ask('press enter');
    await ask('type - paint');
    const read = (name) => (existsSync(`${data}/Notes/${name}`) ? readFileSync(`${data}/Notes/${name}`, 'utf8') : '');
    await until('the file', async () => read('Untitled.md').startsWith('Harbour list\n- ropes\n') && read('Untitled.md').endsWith('- paint'));
    await wait(500);
    const high = await frame();
    if (high[3] <= low[3]) throw new Error(`the window didn't grow: ${low} ${high}`);
    await shot('95-note-typed');
    const w = notes();
    await ask('press ctrl+p');
    await until('the list', () => w.$('.note-row'));
    await wait(500);
    await shot('96-note-switcher');
    const inside = await w.evaluate(() => document.querySelector('.note-switcher').getBoundingClientRect().bottom <= innerHeight);
    if (!inside) throw new Error('the list is cut off');
    await ask('press escape');
    await until('the list to go', async () => !(await w.$('.note-switcher')));
    await wait(400);
    const back = await frame();
    if (Math.abs(back[3] - high[3]) > 2) throw new Error(`it kept the room of the list: ${high} ${back}`);
    // The corner, by a double click beside the title.
    await ask(`click ${back[0] + 60} ${back[1] + 20}`);
    await ask(`click ${back[0] + 60} ${back[1] + 20}`);
    await until('the corner', async () => (await frame())[0] > back[0] + 50);
    results.noteFrames = { low, high, corner: await frame() };
    const open = await ask(`stack ${app.pid}`);
    await ask('press escape');
    await until('the window to go', async () => !notes());
    await until('the focus to go back', async () => (await ask('title')) === before).catch((e) => {
      throw new Error(`${e.message}: "${before}" was in front\n${open}`);
    });
    // It opens again with its text, where it was left.
    await type('show notes');
    await first('Show Notes');
    await page.keyboard.press('Enter');
    await until('the note', async () => (await notes()?.evaluate(() => document.querySelector('.note-text')?.textContent))?.includes('paint'), 15000);
    await wait(500);
    const again = await frame();
    if (Math.abs(again[0] - results.noteFrames.corner[0]) > 2) throw new Error(`it forgot its place: ${again}`);
    await ask('press ctrl+w');
    await until('the window to go', async () => !notes());
  });
  await step('a backup is saved and read back, and settings.json follows both ways', async () => {
    await leave();
    await type('import from raycast');
    await first('Import from Raycast');
    await page.keyboard.press('Enter');
    const settings = () => other('settings');
    await until('the page', async () => settings()?.$('.settings-group[data-name="Export"]'), 15000);
    const w = settings();
    const group = (name) => w.locator(`.settings-group[data-name="${name}"]`);
    const press = (name, title) => group(name).getByRole('button', { name: title, exact: true }).click();
    const answer = async (path) => {
      await wait(500);
      await ask('press ctrl+a');
      await ask(`copy ${path}`);
      await ask('press ctrl+v');
      await ask('press enter');
    };
    await press('Export', 'Export…');
    await until('the save window', async () => (await ask('title')) === 'Save As', 15000);
    await answer(`${files}\\mine.ajar`);
    await until('the backup', async () => existsSync(`${files}/mine.ajar`) && (await group('Export').innerText()).includes('Saved'), 20000);
    await press('Import', 'Choose…');
    await until('the open window', async () => (await ask('title')) === 'Open', 15000);
    await answer(`${files}\\mine.ajar`);
    await until('its parts', async () => (await group('Import').locator('.settings-tick').count()) === 8, 20000);
    await group('Import').scrollIntoViewIfNeeded();
    await wait(400);
    await shot('102-backup');
    // The shortcuts of this PC are the same ones, so nothing is left to do for them.
    await group('Import').getByRole('checkbox', { name: 'Custom Commands' }).click();
    await press('Import', 'Import');
    await until('the summary', async () => (await group('Import Summary').count()) && /setting/.test(await group('Import Summary').innerText()), 20000);
    await wait(400);
    await shot('103-imported');

    const mirror = `${data}/settings.json`;
    await group('Settings File').getByRole('switch').click();
    await until('settings.json', async () => existsSync(mirror));
    const read = () => JSON.parse(readFileSync(mirror, 'utf8'));
    await set('popToRootTimeout', 15);
    await until('the setting in the file', async () => read().general.popToRootSeconds === 15);
    writeFileSync(mirror, JSON.stringify({ general: { popToRootSeconds: 60 } }));
    await until('the file in the settings', async () => (await call('settings.get')).values.popToRootTimeout === 60);
    await group('Settings File').getByRole('switch').click();
    await ask('press alt+f4');
    await until('the window to go', async () => !settings());
  });
  await step('folder sync fills a shared folder and takes what another PC wrote', async () => {
    const shared = `${files}\\shared`;
    mkdirSync(shared, { recursive: true });
    await set('folderSyncPath', shared);
    await set('folderSyncEnabled', true);
    const items = `${shared}/Ajar Sync/Items`;
    // Those being written have another name until they are whole.
    const names = () => (existsSync(items) ? readdirSync(items).filter((n) => n.endsWith('.item')) : []);
    const all = () => names().map((n) => readFileSync(`${items}/${n}`, 'utf8'));
    await until('this PC and its note in the folder', async () => all().some((t) => t.includes('"device"')) && all().some((t) => t.includes('Harbour list')), 20000);
    // A note as another PC would have written it.
    const mine = names().find((n) => readFileSync(`${items}/${n}`, 'utf8').includes('Harbour list'));
    const [head] = readFileSync(`${items}/${mine}`, 'utf8').split('\n');
    const theirs = { ...JSON.parse(head), modifiedAt: Date.now() / 1000, holds: createHash('sha256').update('High at noon').digest('hex') };
    theirs.key = theirs.key.replace('Untitled', 'Tide');
    const name = createHash('sha256').update(`${theirs.source}\0${theirs.key}`).digest('hex').slice(0, 40);
    results.syncItem = head;
    writeFileSync(`${items}/${theirs.source}.${name}.item`, `${JSON.stringify(theirs)}\nHigh at noon`);
    await until('the other note here', async () => existsSync(`${data}/Notes/Tide.md`), 30000);
    await leave();
    await type('ajar settings');
    await first('Ajar Settings');
    await page.keyboard.press('Enter');
    await until('the window', async () => other('settings')?.$('.settings-card'), 15000);
    await other('settings').click('.settings-tab:has-text("Folder Sync")');
    await until('its state', async () => /Up to date/.test(await other('settings').innerText('.settings-detail')), 15000);
    await shot('104-folder-sync');
    await ask('press alt+f4');
    await until('the window to go', async () => !other('settings'));
    await set('folderSyncEnabled', false);
  });
  await step('links open screens, and ask before they do more', async () => {
    const follow = (link) => spawn('cmd', ['/c', 'start', '', link], { stdio: 'ignore', windowsHide: true });
    const query = () => page.evaluate(() => document.querySelector('.panel input')?.value);
    follow('ajar://command/clipboard-history');
    await until('the clipboard history', visible, 15000);
    await ask('press escape');
    await until('hiding', async () => !(await visible()));
    follow('ajar://search?fallbackText=2%2B2');
    const dialog = () => other('dialog')?.evaluate(() => document.body.innerText);
    await until('the question', async () => (await dialog())?.includes('from a link?'), 15000);
    await wait(500);
    await shot('100-link-question');
    // Cancel has the Enter, so nothing runs by accident.
    await ask('press enter');
    await wait(800);
    if (await visible()) throw new Error('Enter let the link run');
    follow('ajar://search?fallbackText=2%2B2');
    await until('the question again', async () => (await dialog())?.includes('from a link?'), 15000);
    await other('dialog').getByText('Run Once').click();
    await until('the typed text', async () => (await visible()) && (await query()) === '2+2');
    await shot('101-link-ran');
    await ask('press escape');
    await ask('press escape');
  });
  await step('widgets read this PC, the clock and the weather', async () => {
    const layout = (...slots) => ({ slots: slots.map(([kind, span]) => ({ kind, span })), hidden: false, hideTitles: false, zones: ['Europe/London', 'Asia/Tokyo', 'America/New_York'] });
    await set('weatherPlace', { city: 'London', latitude: 51.507, longitude: -0.128, zone: 'Europe/London' });
    await set('compactMode', false);
    await set('widgetLayout', layout(['cpu', 3], ['memory', 3], ['network', 3], ['nowPlaying', 3]));
    await ask('press alt+space');
    await until('the palette', visible);
    const text = (kind) => page.evaluate((k) => document.querySelector(`.widget-card[data-kind="${k}"]`)?.textContent ?? '', kind);
    await until('the processor', async () => /\d/.test(await text('cpu')), 15000);
    await until('the memory', async () => /[1-9].*B/.test(await text('memory')));
    await until('the network', async () => /\d.*\/s.*\/s/.test(await text('network')), 15000);
    await until('the player', async () => (await text('nowPlaying')).includes('Nothing playing'), 15000);
    await wait(5000);
    await shot('97-widgets');
    await ask('press up');
    await until('the first card', () => page.evaluate(() => document.querySelector('.widget-card[data-selected]')?.dataset.kind === 'cpu'));
    await ask('press right');
    await until('the next card', () => page.evaluate(() => document.querySelector('.widget-card[data-selected]')?.dataset.kind === 'memory'));
    await set('widgetLayout', layout(['weather', 6], ['worldClocks', 6]));
    await until('the clocks', async () => /Tokyo/.test(await text('worldClocks')));
    await until('the weather', async () => /\d+°[CF]/.test(await text('weather')), 30000);
    await shot('98-widgets-weather');
    await ask('press escape');
    await set('compactMode', true);
    await set('showWidgetsInCompactMode', true);
    await ask('press alt+space');
    await until('the palette', visible);
    await wait(500);
    await shot('99-widgets-compact');
    await ask('press escape');
    await set('showWidgetsInCompactMode', false);
    await set('widgetLayout', layout());
  });
  await step('an app is uninstalled with what it leaves behind', async () => {
    await leave();
    // An app that was only copied here: a folder among the programs, a shortcut, and settings of its own.
    const [roaming, local] = [process.env.APPDATA, process.env.LOCALAPPDATA];
    const folder = `${local}\\Programs\\Tidewater`;
    const settings = [`${roaming}\\Tidewater`, `${local}\\Tidewater`];
    for (const f of [folder, ...settings]) mkdirSync(f, { recursive: true });
    copyFileSync('C:\\Windows\\System32\\charmap.exe', `${folder}\\tidewater.exe`);
    for (const f of settings) writeFileSync(`${f}\\settings.json`, 'x'.repeat(5000));
    const shortcut = `${roaming}\\Microsoft\\Windows\\Start Menu\\Programs\\Tidewater.lnk`;
    const link = `$l = (New-Object -ComObject WScript.Shell).CreateShortcut('${shortcut}'); $l.TargetPath = '${folder}\\tidewater.exe'; $l.Save()`;
    execFileSync('pwsh', ['-NoProfile', '-Command', link]);
    // Windows takes a moment to list a new shortcut.
    await until('the new app', async () => {
      await leave();
      await ask('press alt+space');
      await until('the palette', visible);
      await ask('type tidewater');
      await wait(700);
      return (await titles())[0] === 'Tidewater';
    }, 40000);
    await ask('press ctrl+k');
    await until('the menu', () => page.$('.menu'));
    await page.keyboard.type('uninstall');
    await wait(150);
    await ask('press enter');
    await until('the files', async () => (await page.$$('.row-check')).length === 4);
    await wait(500);
    await shot('78-uninstall');
    results.uninstall = await page.evaluate(() => [document.querySelector('.section-header').textContent, ...[...document.querySelectorAll('.row')].map((r) => r.innerText.replace(/\n+/g, ' | '))]);
    await ask('press enter');
    await until('the question', () => other('dialog')?.$('button'));
    await wait(400);
    results.uninstallAsks = await other('dialog').evaluate(() => document.body.innerText);
    await shot('79-uninstall-question');
    await other('dialog').getByRole('button', { name: 'Move to Recycle Bin' }).click();
    await until('everything to go', async () => ![folder, shortcut, ...settings].some((f) => existsSync(f)), 20000);
    await wait(300);
    await shot('80-uninstalled');
    const list = '(New-Object -ComObject Shell.Application).NameSpace(10).Items() | ForEach-Object { $_.Name }';
    const names = execFileSync('pwsh', ['-NoProfile', '-Command', list]).toString().split(/\r?\n/);
    if (names.filter((n) => n === 'Tidewater').length < 3) throw new Error(`the Recycle Bin holds only ${names.join(', ')}`);
  });
  await step('a room is picked, seen before it is entered, and left again', async () => {
    await leave();
    await ask('press alt+space');
    await until('the palette', visible);
    await ask('type Switch Room');
    await first('Switch Room');
    await ask('press enter');
    await until('the rooms', () => page.$('.panel[data-mode=rooms]'));
    await ask('type Harbour');
    await first('Create Room “Harbour”');
    await ask('press enter');
    await until('the open windows', async () => (await page.$$('.row-place')).length > 1);
    results.roomWindows = await titles();
    await ask('press enter');
    await until('the preview', async () => (await other('preview')?.$$('.room-card'))?.length === 1);
    await page.keyboard.press('ArrowDown');
    await ask('press enter');
    await until('two cards', async () => (await other('preview').$$('.room-card')).length === 2);
    await wait(500);
    if ((await ask('front')) !== 'ajar') throw new Error('the preview took the focus');
    await shot('73-room-preview');
    await ask('press ctrl+enter');
    await gone();
    await until('the preview to go', async () => !(await other('preview')?.$('.room-card')), 15000);
    await wait(500);
    const main = JSON.parse(await ask('frame'));
    results.room = main;
    await shot('74-room');
    const [x, y, , h] = main.area;
    if (Math.abs(main.frame[0] - x) > 1 || Math.abs(main.frame[1] - y) > 1 || Math.abs(main.frame[3] - h) > 1) {
      throw new Error(`the main window stands at ${main.frame} in ${main.area}`);
    }
    await set('windowManagementEnabled', false);
    await wait(1500);
    await shot('75-room-left');
  });
  await step('a subscribed calendar brings its meetings, its icon and a joining card', async () => {
    const at = (minutes) => new Date(Date.now() + minutes * 60000).toISOString().replace(/[-:]|\.\d+/g, '');
    const event = (id, title, start, where) => ['BEGIN:VEVENT', `UID:${id}`, `SUMMARY:${title}`, `DTSTART:${at(start)}`, `DTEND:${at(start + 30)}`, `LOCATION:${where}`, 'END:VEVENT'];
    const feed = ['BEGIN:VCALENDAR', 'X-WR-CALNAME:Harbour', ...event('a', 'Tide Review', 4.5, 'https://meet.google.com/abc-defg-hij'), ...event('b', 'Lunch', 90, 'Canteen'), 'END:VCALENDAR', ''].join('\r\n');
    const server = createServer((_, answer) => answer.end(feed));
    await new Promise((ready) => server.listen(11436, '127.0.0.1', ready));
    server.unref();
    await type('ajar settings');
    await first('Ajar Settings');
    await page.keyboard.press('Enter');
    await until('the window', async () => other('settings')?.$('.settings-card'), 15000);
    const w = other('settings');
    await w.click('.settings-tab:has-text("Calendar")');
    await w.getByRole('switch').first().click();
    await until('the question', async () => (await other('dialog')?.$('.dialog')) != null);
    await wait(400);
    await ask('press enter');
    await w.getByRole('button', { name: 'Subscribe to a Calendar…' }).click();
    await w.getByRole('textbox', { name: 'Address' }).fill('http://127.0.0.1:11436/team.ics');
    await w.getByRole('button', { name: 'Add', exact: true }).click();
    await until('the calendar', async () => (await w.innerText('.settings-detail')).includes('Harbour'), 15000);
    await shot('36-calendar-settings');
    await ask('press alt+f4');
    await until('the window to go', async () => !other('settings'));
    await set('calendarMenuBarDisplay', 2);
    await shown();
    // The compact bar has no card, and the last search is still there.
    await set('compactMode', false);
    await page.keyboard.press('Control+A');
    await page.keyboard.press('Backspace');
    await until('the card', async () => (await card()).includes('Tide Review'), 15000);
    await shot('37-meeting-card');
    await leave();
  });
  await step('the camera opens on a test picture and takes a photo', async () => {
    await type('open camera');
    await first('Open Camera');
    await page.keyboard.press('Enter');
    const camera = () => other('camera');
    const said = () => other('hud')?.evaluate(() => document.querySelector('.hud')?.textContent);
    const plays = () => until('the picture', async () => (await camera()?.evaluate(() => document.querySelector('video')?.videoWidth)) > 0, 20000);
    await plays();
    await wait(800);
    await shot('38-camera');
    await ask('press enter');
    await until('the photo', async () => (await said())?.includes('Photo copied'), 15000);
    await set('cameraPreview', true);
    await type('join next meeting');
    await first('Join Next Meeting');
    await page.keyboard.press('Enter');
    await plays();
    await wait(800);
    await shot('39-camera-preview');
    await ask('press escape');
    await until('it to close', async () => !(await camera()?.$('.camera')));
    await set('cameraPreview', false);
    await set('calendarEnabled', false);
  });
  const memory = async () => {
    // Notepad and the like are started by the test, not by Ajar for itself.
    const parts = (await ask(`memory ${app.pid}`)).split(',').filter((p) => /^(ajar|msedgewebview2):/.test(p));
    return { total: +parts.reduce((n, p) => n + Number(p.split(':')[1]), 0).toFixed(1), parts };
  };
  await step('a speech model is fetched, and Dictation says why it can not listen', async () => {
    await type('ajar settings');
    await first('Ajar Settings');
    await page.keyboard.press('Enter');
    await until('the window', async () => other('settings')?.$('.settings-card'), 15000);
    const w = other('settings');
    await w.click('.settings-tab:has-text("Dictation")');
    await w.getByRole('switch').first().click();
    await until('the question', async () => (await other('dialog')?.$('.dialog')) != null);
    await wait(400);
    await ask('press enter');
    await w.getByRole('button', { name: 'Download', exact: true }).click();
    await until('the progress', async () => (await w.$('progress')) != null);
    await wait(700);
    await shot('112-model-downloading');
    await until('the model', async () => (await w.innerText('.settings-detail')).includes('Installed\n'), 120000);
    await shot('113-model-installed');
    await ask('press alt+f4');
    await until('the window to go', async () => !other('settings'));
    await call('drive.dictate');
    const said = () => other('hud')?.evaluate(() => document.querySelector('.hud')?.textContent);
    await until('an answer', async () => (await said()) || (await other('dictation')?.$('.dictation')), 15000);
    results.dictation = (await said()) ?? 'listening';
    await shot('114-dictation');
    await ask('press escape');
    await wait(500);
  });
  await step('memory is measured shown and hidden, and a long rest costs no time', async () => {
    await shown();
    await wait(3000);
    results.memoryWarmMB = await memory();
    await leave();
    await wait(20000);
    results.memoryHiddenMB = await memory();
    // It has rested longer than anything here lets it, and must come as quickly as ever.
    const painted = page.evaluate(
      () =>
        new Promise((done) => {
          const look = () => (document.querySelector('.panel[data-visible]') ? requestAnimationFrame(() => done(Date.now())) : requestAnimationFrame(look));
          look();
        }),
    );
    await wait(100);
    const from = Date.now();
    await ask('press alt+space');
    results.showAfterRestMs = (await painted) - from;
    if (results.showAfterRestMs > 500) throw new Error(`it took ${results.showAfterRestMs} ms`);
    await shot('40-after-rest');
  });
  // The last one, as it ends this process.
  await step('another language comes with a relaunch', async () => {
    await leave();
    await set('language', 'de');
    await until('the question', () => other('dialog')?.$('button'));
    await wait(400);
    await shot('110-relaunch');
    await other('dialog').getByRole('button', { name: 'Relaunch' }).click();
    await until('the end of it', () => app.exitCode !== null, 20000);
    await browser.close().catch(() => {});
    browser = undefined;
    await until('the new one', async () => {
      browser ??= await chromium.connectOverCDP('http://127.0.0.1:9222').catch(() => undefined);
      page = browser?.contexts()[0]?.pages().find((p) => p.url().includes('view=palette'));
      return page && (await page.$('.panel'));
    }, 40000);
    await keepAwake();
    if (!(await visible())) await ask('press alt+space');
    await until('the palette', visible);
    await until('German', () => page.evaluate(() => document.querySelector('.panel input')?.placeholder === 'Nach Apps und Befehlen suchen …'));
    await shot('111-german');
  });
} finally {
  results.failures = failures;
  writeFileSync(`${out}/results.json`, JSON.stringify(results, null, 2));
  console.log(JSON.stringify(results, null, 2));
  await browser?.close().catch(() => {});
  const ended = app.exitCode === null && new Promise((done) => app.once('exit', done));
  app.kill();
  await ended;
  // The one that came with the relaunch.
  try {
    execFileSync('taskkill', ['/im', 'ajar.exe', '/f'], { stdio: 'ignore' });
  } catch {
    // There was none.
  }
  helper.stdin.end();
  for (const made of [data, resolve('ci-out-files')]) {
    try {
      rmSync(made, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    } catch (e) {
      // Notepad still sits in the folder of the file it was given.
      console.log(`left behind: ${e.message}`);
    }
  }
}
process.exit(failures.length ? 1 : 0);
