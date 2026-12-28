// Fetches the speech library `crates/dictation` links, checked, into target/speech: npm run speech [linux-x64|win-x64|win-arm64]
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, renameSync } from 'node:fs';
import { join } from 'node:path';

const VERSION = '2.0.4';
const archives = {
  'linux-x64': ['linux-x64-static-lib', '26b2dcc7d07885bf3d0662c656bd6f8bdd24f83dad024fead68b1571aba052ed'],
  'win-x64': ['win-x64-static-MT-Release-lib', 'e20324f24f74efd6977b7b17bd21f0304e019c49f57f03fc81b40302c29a2be3'],
  'win-arm64': ['win-arm64-static-MT-Release-lib', 'dac9004b09269b4f529e011a3db311b0d4305a72468d764d817a43b2ac8f5a2a'],
};
const target = process.argv[2] ?? `${process.platform === 'win32' ? 'win' : process.platform}-${process.arch}`;
if (!archives[target]) throw new Error(`There is no speech library for ${target}.`);
const [name, sum] = archives[target];
const folder = join(import.meta.dirname, '../target/speech');
const file = `sherpa-onnx-v${VERSION}-${name}.tar.bz2`;
const place = join(folder, file);
const isRight = (path) => existsSync(path) && createHash('sha256').update(readFileSync(path)).digest('hex') === sum;
if (!isRight(place)) {
  mkdirSync(folder, { recursive: true });
  // curl comes with Windows, and goes through a proxy where there is one.
  execFileSync('curl', ['-fsSL', '--retry', '4', '-o', `${place}.part`, `https://github.com/k2-fsa/sherpa-onnx/releases/download/v${VERSION}/${file}`], { stdio: 'inherit' });
  if (!isRight(`${place}.part`)) throw new Error(`${file} is not the file it should be.`);
  renameSync(`${place}.part`, place);
}
console.log(`${file} is in target/speech.`);
