// Everything Ajar is built with and whose terms it has to pass on, in one file that ships with it:
//   node scripts/release/licences.mjs <out.txt> [rust target]
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [out, target = 'x86_64-pc-windows-msvc'] = process.argv.slice(2);
if (!out) throw new Error('Name the file to write.');
const root = join(import.meta.dirname, '../..');

/** Under these a work can become part of one that is AGPL-3.0-or-later as a whole. */
const fits = new Set('0BSD Apache-2.0 BSD-2-Clause BSD-3-Clause BSL-1.0 CC0-1.0 CDLA-Permissive-2.0 ISC MIT MIT-0 MPL-2.0 OFL-1.1 Unicode-3.0 Unlicense Zlib bzip2-1.0.6 AGPL-3.0-or-later'.split(' '));
/** Whether an SPDX expression can be met with the licences above. */
export function isMet(expression) {
  const words = expression.replaceAll('/', ' OR ').match(/[()]|[^\s()]+/g) ?? [];
  let at = 0;
  const one = () => {
    if (words[at] === '(') {
      at++;
      const inside = any();
      at++;
      return inside;
    }
    const met = fits.has(words[at++]);
    // An exception only ever adds a permission.
    if (words[at] === 'WITH') at += 2;
    return met;
  };
  const all = () => {
    let met = one();
    while (words[at] === 'AND') at++, (met = one() && met);
    return met;
  };
  const any = () => {
    let met = all();
    while (words[at] === 'OR') at++, (met = all() || met);
    return met;
  };
  return words.length > 0 && any() && at === words.length;
}
const isText = (name) => /^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(name) && !/\.(rs|js|json|toml|html)$/i.test(name);
const textsIn = (folder) => {
  const read = (at) => (existsSync(at) ? readdirSync(at, { withFileTypes: true }).filter((f) => f.isFile() && isText(f.name)).map((f) => readFileSync(join(at, f.name), 'utf8')) : []);
  return [...read(folder), ...read(join(folder, 'LICENSES'))];
};

/** @type {{ name: string, version: string, licence: string, home: string, texts: string[] }[]} */
const works = [];

const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', target], { cwd: root, maxBuffer: 1 << 28 }));
const packages = new Map(metadata.packages.map((p) => [p.id, p]));
const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]));
const seen = new Set();
const walk = (id) => {
  if (seen.has(id)) return;
  seen.add(id);
  // What only builds or tests the app is no part of it.
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) walk(d.pkg);
};
for (const p of metadata.packages) if (['ajar', 'ajar-dictation'].includes(p.name) && !p.source) walk(p.id);
for (const id of seen) {
  const p = packages.get(id);
  if (!p.source) continue;
  works.push({ name: p.name, version: p.version, licence: p.license ?? '', home: p.repository ?? '', texts: textsIn(join(p.manifest_path, '..')) });
}

const lock = JSON.parse(readFileSync(join(root, 'package-lock.json'), 'utf8')).packages;
const bundled = new Set();
const add = (name) => {
  if (bundled.has(name) || name.startsWith('@types/')) return;
  bundled.add(name);
  const folder = join(root, 'node_modules', name);
  const p = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'));
  works.push({ name, version: p.version, licence: p.license, home: `https://www.npmjs.com/package/${name}`, texts: textsIn(folder) });
  Object.keys(lock[`node_modules/${name}`]?.dependencies ?? {}).forEach(add);
};
Object.keys(lock.ui.dependencies).forEach(add);
// The extension host carries these inside its one file.
['react', 'react-reconciler'].forEach(add);

const file = (name) => readFileSync(join(root, 'licences', name), 'utf8');
/** Linked without a package that would bring its text. */
const library = (name, licence, home, ...files) => works.push({ name, version: '', licence, home: `https://github.com/${home}`, texts: files.map(file) });
library('WebView2 loader', 'BSD-3-Clause', 'MicrosoftEdge/WebView2Feedback', 'webview2-loader.txt', 'webview2-loader-notices.txt');
library('sherpa-onnx', 'Apache-2.0', 'k2-fsa/sherpa-onnx', 'sherpa-onnx.txt');
library('ONNX Runtime', 'MIT', 'microsoft/onnxruntime', 'onnxruntime.txt', 'onnxruntime-notices.txt');
library('kaldi-native-fbank, kaldi-decoder, simple-sentencepiece', 'Apache-2.0', 'k2-fsa', 'sherpa-onnx.txt');
library('kaldifst, kaldi-native-io, OpenFst', 'Apache-2.0', 'k2-fsa/kaldifst', 'kaldi.txt');
library('KISS FFT', 'BSD-3-Clause', 'mborgerding/kissfft', 'kissfft.txt', 'kissfft-bsd.txt');
library('utf8proc', 'MIT AND Unicode-3.0', 'JuliaStrings/utf8proc', 'utf8proc.txt');
library('JSON for Modern C++', 'MIT', 'nlohmann/json', 'json.txt');

for (const w of works) if (w.name.startsWith('webview2-com') && !w.texts.length) w.texts.push(file('webview2-rs.txt'));

const wrong = works.filter((w) => !isMet(w.licence));
if (wrong.length) throw new Error(`Not known to fit AGPL-3.0-or-later: ${wrong.map((w) => `${w.name} (${w.licence || 'none'})`).join(', ')}`);

works.sort((a, b) => a.name.localeCompare(b.name, 'en') || a.version.localeCompare(b.version, 'en'));
const label = (w) => [w.name, w.version].filter(Boolean).join(' ');
/** The same words are printed once, below everyone who uses them. */
const texts = new Map();
for (const w of works) {
  for (const text of w.texts.map((t) => t.replaceAll('\r\n', '\n').trim()).filter(Boolean)) {
    const key = text.replace(/\s+/g, ' ');
    if (!texts.has(key)) texts.set(key, { text, of: [] });
    if (!texts.get(key).of.includes(label(w))) texts.get(key).of.push(label(w));
  }
}
const line = '='.repeat(80);
writeFileSync(
  out,
  [
    'Software of others that is part of this program, and its licences.',
    'What else it carries, such as fonts, icons and word lists, is in NOTICE.md.',
    '',
    ...works.map((w) => `${label(w)}: ${w.licence}${w.home ? `, ${w.home}` : ''}`),
    ...[...texts.values()].map((t) => `\n${line}\n${t.of.join(', ')}\n${line}\n\n${t.text}`),
    '',
  ].join('\n'),
);
const bare = works.filter((w) => !w.texts.length).map(label);
console.log(`${works.length} works, ${texts.size} texts${bare.length ? `; without a text of their own: ${bare.join(', ')}` : ''}`);
