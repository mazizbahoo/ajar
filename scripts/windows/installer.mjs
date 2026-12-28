// Installs what scripts/release/build.mjs made, starts it, installs over it, removes it, and tries the portable copy:
//   node scripts/windows/installer.mjs <x64|arm64>
// It changes the user it runs for, so it is meant for a machine that is thrown away.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const arch = process.argv[2];
const { name, appId, executable, urlScheme } = JSON.parse(readFileSync('brand.json', 'utf8'));
const dist = resolve('target/dist');
const files = readdirSync(dist);
const find = (end) => join(dist, files.find((f) => f.endsWith(`-${arch}${end}`)) ?? `nothing ends with -${arch}${end}`);
const [setup, zip] = [find('-setup.exe'), find('.zip')];
const { LOCALAPPDATA: local, APPDATA: roaming, SystemRoot: windows } = process.env;
const [folder, data, cache] = [join(local, 'Programs', name), join(roaming, name), join(local, appId)];
const uninstall = `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${name}`;
const link = `HKCU\\Software\\Classes\\${urlScheme}\\shell\\open\\command`;
const shortcut = join(roaming, 'Microsoft\\Windows\\Start Menu\\Programs', `${name}.lnk`);

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (what, done, most = 60000) => {
  for (const end = Date.now() + most; !done(); await wait(250)) if (Date.now() > end) throw new Error(`Waited too long for ${what}`);
};
const check = (what, holds) => {
  if (!holds) throw new Error(`Not so: ${what}`);
  console.log(`  ok  ${what}`);
};
const query = (...args) => spawnSync('reg', ['query', ...args], { encoding: 'utf8' });
const value = (key, item) => /REG_\w+\s+(.*)/.exec(query(key, ...(item ? ['/v', item] : ['/ve'])).stdout ?? '')?.[1].trim();
const has = (key) => query(key).status === 0;
const running = (program = `${executable}.exe`) => execFileSync('tasklist', ['/fi', `imagename eq ${program}`, '/nh', '/fo', 'csv'], { encoding: 'utf8' }).toLowerCase().includes(program);
const secrets = () => execFileSync('cmdkey', ['/list'], { encoding: 'utf8' }).includes(`${name}/trial`);
/** What the program was made for, as its header has it. */
const machine = (path) => {
  const bytes = readFileSync(path);
  return { 0x8664: 'x64', 0xaa64: 'arm64' }[bytes.readUInt16LE(bytes.readUInt32LE(0x3c) + 4)];
};
const start = (program) => spawn(program, ['--background'], { detached: true, stdio: 'ignore' }).unref();
const whole = [`${executable}.exe`, 'ajar-dictation.exe', 'LICENSE', 'NOTICE.md', 'THIRD-PARTY.txt'];

let place = folder;
const steps = {
  async 'it installs without asking for anything'() {
    execFileSync(setup, ['/S'], { timeout: 180000 });
    const at = value(uninstall, 'InstallLocation')?.replaceAll('"', '');
    check(`it is listed among the apps, at ${at}`, at);
    place = at;
    for (const f of whole) check(`${f}, ${statSync(join(place, f)).size} bytes`, existsSync(join(place, f)));
    check(`the programs are for ${arch}`, whole.slice(0, 2).every((f) => machine(join(place, f)) === arch));
    check('it has a place in the Start menu', existsSync(shortcut));
    check('it names its version and publisher', value(uninstall, 'DisplayVersion') && value(uninstall, 'Publisher') === 'mazizbahoo');
  },
  async 'it starts and keeps its data apart from the program'() {
    start(join(place, `${executable}.exe`));
    await until('its settings', () => existsSync(data));
    await until('its links', () => value(link));
    await wait(5000);
    check('it is still running', running());
    check(`${urlScheme}:// opens it`, value(link).toLowerCase().includes(place.toLowerCase()));
    check('its data is in its own folder', readdirSync(data).length > 0);
    check('the program folder holds only the program', readdirSync(place).sort((a, b) => a.localeCompare(b)).join() === [...whole, 'uninstall.exe'].sort((a, b) => a.localeCompare(b)).join());
  },
  async 'dictation has what it needs'() {
    // Without arguments it says how it is used; one that lacks a library doesn't even start.
    const { status, error } = spawnSync(join(place, 'ajar-dictation.exe'), [], { timeout: 20000, input: '' });
    check(`its helper runs (${status})`, !error && status !== null && status >= 0 && status < 0x80000000);
  },
  async 'a newer installer takes over from the one that runs'() {
    execFileSync(setup, ['/S'], { timeout: 180000 });
    check('it closed what was running', !running());
    check('the data is still there', existsSync(data));
    start(join(place, `${executable}.exe`));
    await until('it to run again', running);
    await wait(3000);
  },
  async 'removing it with its data leaves nothing'() {
    execFileSync('cmdkey', [`/generic:${name}/trial`, `/user:${name}`, '/pass:nothing']);
    check('there is a secret to forget', secrets());
    execFileSync(join(place, 'uninstall.exe'), ['/S', '/DELETEAPPDATA'], { timeout: 180000 });
    // It goes on in a copy of itself.
    await until('the program to go', () => !existsSync(place) && !has(uninstall), 90000);
    await wait(2000);
    check('nothing runs', !running());
    check('no shortcut', !existsSync(shortcut));
    check('no links', !value(link));
    check('no settings', !existsSync(data));
    check('no cache', !existsSync(cache));
    check('no secrets', !secrets());
  },
  async 'the portable copy keeps to itself'() {
    const at = resolve('target/portable');
    mkdirSync(at, { recursive: true });
    execFileSync(`${windows}\\System32\\tar.exe`, ['-xf', zip, '-C', at]);
    check('it is whole', [...whole, 'portable'].every((f) => existsSync(join(at, f))));
    start(join(at, `${executable}.exe`));
    await until('its data', () => existsSync(join(at, 'data')));
    await wait(5000);
    check('it is running', running());
    check('its data is beside it', readdirSync(join(at, 'data')).length > 0);
    check('and nowhere else', !existsSync(data) && !existsSync(cache) && !has(uninstall));
    execFileSync('taskkill', ['/f', '/im', `${executable}.exe`]);
  },
};

let failed = 0;
for (const [title, step] of Object.entries(steps)) {
  console.log(title);
  try {
    await step();
  } catch (e) {
    failed++;
    console.log(`  FAILED  ${e.message}`);
  }
}
console.log(failed ? `${failed} failed` : `The ${arch} installer (${(statSync(setup).size / 1e6).toFixed(1)} MB) and archive (${(statSync(zip).size / 1e6).toFixed(1)} MB) do what they should.`);
process.exit(failed ? 1 : 0);
