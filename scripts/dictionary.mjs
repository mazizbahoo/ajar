// Writes crates/core/data/dictionary.bin from WordNet (definitions and synonyms) and CMUdict (pronunciations).
// Both come from npm with a fixed version. `node scripts/dictionary.mjs [folder]`, where the folder keeps the downloads.
//
// The file: three counts (blocks of words, blocks of meanings, length of the list of first words), the blocks'
// ends, the first word of each block of words, and the blocks themselves, each one deflated text.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { deflateRawSync } from 'node:zlib';

const MEANINGS = 128;
const WORDS = 512;
const dir = resolve(process.argv[2] ?? mkdtempSync(join(tmpdir(), 'dictionary-')));
const unpack = (name, version) => {
  const to = join(dir, name);
  mkdirSync(to, { recursive: true });
  const [{ filename }] = JSON.parse(execFileSync('npm', ['pack', '--json', '--silent', `${name}@${version}`], { cwd: to, encoding: 'utf8' }));
  execFileSync('tar', ['xzf', filename], { cwd: to });
  return join(to, 'package');
};
const wordnet = unpack('wordnet-db', '3.1.14');
const { dictionary: spoken } = await import(pathToFileURL(join(unpack('cmu-pronouncing-dictionary', '3.0.0'), 'index.js')));

const read = (name) => readFileSync(join(wordnet, 'dict', name), 'utf8').split('\n').filter((l) => l && !l.startsWith('  '));
const say = (word) => word.replace(/\((a|p|ip)\)$/, '').replaceAll('_', ' ');

// ---- Meanings
const ids = new Map();
const meanings = [];
for (const [part, kind] of [['noun', 'n'], ['verb', 'v'], ['adj', 'a'], ['adv', 'r']]) {
  for (const line of read(`data.${part}`)) {
    const bar = line.indexOf(' | ');
    const f = line.slice(0, bar).split(' ');
    const count = parseInt(f[3], 16);
    const words = Array.from({ length: count }, (_, i) => say(f[4 + i * 2]));
    let at = 4 + count * 2;
    const links = Array.from({ length: Number(f[at++]) }, () => f.slice(at, (at += 4)));
    ids.set(kind + f[0], meanings.length);
    meanings.push({ words, links, gloss: line.slice(bar + 3).trim() });
  }
}
const target = ([, offset, kind]) => meanings[ids.get(kind + offset)];
const lines = meanings.map(({ words, links, gloss }) => {
  // The examples follow the definition in quotes, some with their author.
  const at = gloss.search(/(^|[;:,]?\s+)"/);
  const definition = (at < 0 ? gloss : gloss.slice(0, at)).replace(/[;:,\s]+$/, '');
  const examples = at < 0 ? [] : gloss.slice(at).split(/"\s*;\s*(?=")/).map((e) => e.trim().replace(/^[;:,\s]*"/, '').replace(/";?$/, '').replace(/"\s*(-+)\s*/, ' — ').replaceAll('"', '').trim());
  const similar = links.filter((l) => l[0] === '&').map((l) => target(l).words[0]);
  const opposite = links.filter((l) => l[0] === '!').map((l) => `${words[parseInt(l[3].slice(0, 2), 16) - 1]}>${target(l).words[parseInt(l[3].slice(2), 16) - 1]}`);
  return [words.join('|'), definition, examples.filter(Boolean).join('|'), [...new Set(similar)].join('|'), opposite.join('|')].join('\t');
});

// ---- Words
const counts = new Map();
for (const line of read('index.sense')) {
  const [key, offset, , count] = line.split(' ');
  const [word, rest] = key.split('%');
  const kind = { 1: 'n', 2: 'v', 3: 'a', 4: 'r', 5: 'a' }[rest[0]];
  counts.set(`${word} ${kind}${offset}`, Number(count));
}
const vowels = { AA: 'ɑ', AE: 'æ', AH: 'ʌ', AO: 'ɔ', AW: 'aʊ', AY: 'aɪ', EH: 'ɛ', ER: 'ɝ', EY: 'eɪ', IH: 'ɪ', IY: 'i', OW: 'oʊ', OY: 'ɔɪ', UH: 'ʊ', UW: 'u' };
const consonants = { B: 'b', CH: 'tʃ', D: 'd', DH: 'ð', F: 'f', G: 'ɡ', HH: 'h', JH: 'dʒ', K: 'k', L: 'l', M: 'm', N: 'n', NG: 'ŋ', P: 'p', R: 'r', S: 's', SH: 'ʃ', T: 't', TH: 'θ', V: 'v', W: 'w', Y: 'j', Z: 'z', ZH: 'ʒ' };
// What a syllable may begin with, so that the stress mark stands before all of it.
const onsets = new Set('P R|P L|P Y|B R|B L|B Y|T R|T W|D R|D W|K R|K L|K W|K Y|G R|G L|G W|F R|F L|F Y|V Y|TH R|SH R|HH Y|M Y|S P|S T|S K|S M|S N|S L|S W|S F|S P R|S P L|S T R|S K R|S K W|S P Y|S K Y'.split('|'));
const ipa = (sounds) => {
  const all = sounds.split(' ');
  const isVowel = (s) => /\d$/.test(s);
  const several = all.filter(isVowel).length > 1;
  const out = all.map((s) => (s === 'AH0' ? 'ə' : s === 'ER0' ? 'ɚ' : (consonants[s] ?? vowels[s.slice(0, -1)])));
  if (several) {
    all.forEach((s, i) => {
      if (!/[12]$/.test(s)) return;
      let from = i;
      while (from > 0 && !isVowel(all[from - 1]) && all[from - 1] !== 'NG' && (from === i || onsets.has(all.slice(from - 1, i).join(' ')))) from--;
      if (!all.slice(0, from).some(isVowel)) from = 0;
      out[from] = (s.endsWith('1') ? 'ˈ' : 'ˌ') + out[from];
    });
  }
  return out.join('');
};
const words = new Map();
for (const [part, kind] of [['noun', 'n'], ['verb', 'v'], ['adj', 'a'], ['adv', 'r']]) {
  for (const line of read(`index.${part}`)) {
    const f = line.trim().split(/\s+/);
    const offsets = f.slice(-Number(f[2]));
    const uses = offsets.map((o) => counts.get(`${f[0]} ${kind}${o}`) ?? 0);
    const entry = words.get(f[0]) ?? words.set(f[0], []).get(f[0]);
    entry.push({ kind, uses: uses.reduce((a, b) => a + b), senses: offsets.map((o) => ids.get(kind + o)) });
  }
}
const sorted = [...words].map(([key, parts]) => {
  const name = key.replaceAll('_', ' ');
  // The part of speech used most comes first; the index holds nouns first where nothing was counted.
  parts.sort((a, b) => b.uses - a.uses);
  const title = meanings[parts[0].senses[0]].words.find((w) => w.toLowerCase() === name) ?? name;
  const sounds = Array.from({ length: 4 }, (_, i) => spoken[i ? `${name}(${i + 1})` : name] ?? (i ? spoken[`${name}(${i})`] : undefined)).filter(Boolean);
  const said = [...new Set(sounds.map(ipa))].join(', ');
  return [name, [name, title === name ? '' : title, said, parts.map((p) => p.kind + p.senses.join(',')).join(' ')].join('\t')];
}).sort(([a], [b]) => (Buffer.from(a) < Buffer.from(b) ? -1 : Buffer.compare(Buffer.from(a), Buffer.from(b))));

const cut = (all, size) => Array.from({ length: Math.ceil(all.length / size) }, (_, i) => all.slice(i * size, (i + 1) * size));
const wordBlocks = cut(sorted, WORDS);
const meaningBlocks = cut(lines, MEANINGS);
const firsts = Buffer.from(wordBlocks.map((b) => b[0][0]).join('\n'));
const blocks = [...wordBlocks.map((b) => b.map((w) => w[1])), ...meaningBlocks].map((b) => deflateRawSync(b.join('\n'), { level: 9 }));
let end = 0;
const numbers = [wordBlocks.length, meaningBlocks.length, firsts.length, ...blocks.map((b) => (end += b.length))];
const head = Buffer.alloc(numbers.length * 4);
numbers.forEach((n, i) => head.writeUInt32LE(n, i * 4));
const file = Buffer.concat([head, firsts, ...blocks]);
writeFileSync('crates/core/data/dictionary.bin', file);
console.log(`${sorted.length} words, ${lines.length} meanings, ${file.length} bytes`);
for (const w of ['mango', 'good', 'run', 'paris', 'library']) console.log(words.has(w) && sorted.find(([k]) => k === w)[1].slice(0, 120));
console.log(lines[ids.get('a01126910')], '\n', lines[ids.get('n05167108')]);
