// The installer and the portable archive for one kind of processor, on Windows: node scripts/release/build.mjs <x64|arm64>
// They end up in target/dist. The interface and the extension host have to be built first.
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const arch = process.argv[2];
const target = { x64: 'x86_64-pc-windows-msvc', arm64: 'aarch64-pc-windows-msvc' }[arch];
if (!target) throw new Error('Say x64 or arm64.');
process.chdir(join(import.meta.dirname, '../..'));
const run = (program, ...args) => execFileSync(program, args, { stdio: 'inherit' });
const node = (...args) => run(process.execPath, ...args);

const { name, executable } = JSON.parse(readFileSync('brand.json', 'utf8'));
const version = /^version = "(.+)"/m.exec(readFileSync('Cargo.toml', 'utf8'))[1];
const [stage, dist, built] = ['target/stage', 'target/dist', `target/${target}/release`];
rmSync(stage, { recursive: true, force: true });
for (const f of [stage, dist]) mkdirSync(f, { recursive: true });

node('scripts/speech.mjs', `win-${arch}`);
run('cargo', 'build', '--release', '--locked', '-p', 'ajar-dictation', '--target', target);
copyFileSync(`${built}/ajar-dictation.exe`, `${stage}/ajar-dictation.exe`);
node('scripts/release/licences.mjs', `${stage}/THIRD-PARTY.txt`, target);

// The program inside both is the same one.
const bundles = `${built}/bundle/nsis`;
rmSync(bundles, { recursive: true, force: true });
node('node_modules/@tauri-apps/cli/tauri.js', 'build', '--target', target, '--config', 'src-tauri/tauri.release.conf.json', '--bundles', 'nsis', '--ci', '--', '--locked');
const [setup, ...more] = readdirSync(bundles).filter((f) => f.endsWith('.exe'));
if (!setup || more.length) throw new Error(`One installer was expected in ${bundles}.`);
renameSync(join(bundles, setup), `${dist}/${name}-${version}-${arch}-setup.exe`);

copyFileSync(`${built}/${executable}.exe`, `${stage}/${executable}.exe`);
for (const f of ['LICENSE', 'NOTICE.md']) copyFileSync(f, `${stage}/${f}`);
// This is what makes a copy keep its data beside itself.
writeFileSync(`${stage}/portable`, '');
const zip = `${dist}/${name}-${version}-${arch}.zip`;
if (existsSync(zip)) rmSync(zip);
run(`${process.env.SystemRoot}\\System32\\tar.exe`, '-a', '-c', '-f', zip, '-C', stage, ...readdirSync(stage));
console.log(readdirSync(dist).join('\n'));
