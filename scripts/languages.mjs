// The interface's languages, in locale/<language>.json, keyed by the English text.
//   node scripts/languages.mjs check             every text of ours is there in every language, with its values
//   node scripts/languages.mjs pull <tinycast>   takes what is missing from the original's catalogs, and names the rest
//   node scripts/languages.mjs add <file.json>   takes {"English": {"de": …, …}} and brings everything in order
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const LANGUAGES = ['de', 'es', 'fr', 'ja', 'ko', 'pt', 'ru', 'zh-Hans'];
const brand = JSON.parse(readFileSync('brand.json', 'utf8')).name;
const files = (dir, ends) =>
  readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((f) => f.isFile() && ends.some((e) => f.name.endsWith(e)))
    .map((f) => join(f.parentPath, f.name))
    .sort();
const STRING = String.raw`"((?:[^"\\]|\\[^])*)"`;
const plain = (raw) =>
  raw.replace(/\\\r?\n\s*/g, '').replace(/\\u\{([0-9a-f]+)\}/gi, (_, h) => String.fromCodePoint(parseInt(h, 16))).replace(/\\([^])/g, (_, c) => ({ n: '\n', t: '\t' })[c] ?? c);

/** Every text the app can show: English for many → English for one, or null. */
function ours() {
  const all = new Map();
  const add = (raw, one = null) => {
    const text = plain(raw);
    if (/\p{L}/u.test(text)) all.set(text, one ?? all.get(text) ?? null);
  };
  // Where a constructor translates the title it is given.
  const titles = [
    String.raw`Line::(?:new|action)\(\s*${STRING}`, String.raw`\.group\(\s*${STRING}`, String.raw`\.feature(?:_commands)?\(\s*${STRING}`,
    String.raw`\.category\([^")]*?${STRING}`, String.raw`\bl10n::name\(\s*${STRING}`, String.raw`Some\(\(\s*${STRING},\s*Key::`, String.raw`const TITLE: &str = ${STRING}`,
  ];
  for (const file of [...files('crates', ['.rs']), ...files('src-tauri/src', ['.rs'])]) {
    if (!/\/src\//.test(file) || /\/bin\/|fake\.rs$/.test(file)) continue;
    const source = readFileSync(file, 'utf8').split('#[cfg(test)]\nmod ')[0];
    for (const m of source.matchAll(new RegExp(String.raw`\btr!\(\s*${STRING}`, 'g'))) add(m[1]);
    // A condition may choose the text.
    for (const m of source.matchAll(new RegExp(String.raw`\bcounted!\((?:[^"]|"(?=\w+"\]))*?${STRING}\s*,\s*${STRING}`, 'g'))) add(m[2], plain(m[1]));
    for (const title of titles) for (const m of source.matchAll(new RegExp(title, 'g'))) add(m[1]);
  }
  // Tables of names: what starts with a capital there is shown.
  const tables = {
    'crates/core/src/settings_search.rs': null, 'crates/core/src/settings.rs': /impl SettingsTab[^]*/, 'crates/core/src/palette.rs': /modes! \{[^]*?\n\}/,
    'crates/core/src/launcher/entry.rs': /match self \{\s*Kind::Application => d\([^]*?\n {8}\}/, 'crates/core/src/launcher/commands.rs': null, 'crates/core/src/launcher/actions.rs': null,
    'crates/core/src/launcher/stores.rs': /pub fn open_verb[^]*?\n {4}\}/, 'crates/core/src/calc/units.rs': /Length "length"[^]*?Compound[^\n]*/,
  };
  for (const [file, part] of Object.entries(tables)) {
    let text = readFileSync(file, 'utf8').split('#[cfg(test)]\nmod ')[0];
    if (part) text = text.match(part)[0];
    text = text.replace(/concat!\(([^)]*brand!\(\)[^)]*)\)/g, (_, inner) => `"${inner.split(',').map((p) => (p.includes('brand!') ? '%@' : p.trim().slice(1, -1))).join('')}"`);
    text = text.replace(/\/\/.*/g, '');
    for (const m of text.matchAll(new RegExp(STRING, 'g'))) if (/^[A-Z%“]/.test(m[1])) add(m[1]);
  }
  for (const [text, one] of pages()) all.set(text, one ?? all.get(text) ?? null);
  return all;
}

/** The page's own texts, the same way. */
function pages() {
  const all = new Map();
  for (const file of files('ui/src', ['.ts', '.tsx'])) {
    const source = readFileSync(file, 'utf8');
    for (const m of source.matchAll(/\bt\(\s*'((?:[^'\\]|\\.)*)'/g)) all.set(plain(m[1]), null);
    for (const m of source.matchAll(/\bcounted\([^']*'([^']*)', '([^']*)'/g)) all.set(m[2], m[1]);
  }
  // The tools of a note and its headings.
  const notes = readFileSync('ui/src/notes/Notes.tsx', 'utf8');
  for (const m of notes.matchAll(/\['[\w.]+', '([^']+)', 'Ctrl|\[\d, '([^']+)'\]/g)) all.set(m[1] ?? m[2], null);
  return all;
}

const load = (language) => (existsSync(`locale/${language}.json`) ? JSON.parse(readFileSync(`locale/${language}.json`, 'utf8')) : {});
/** Only what the app still says, in order; the page's own texts also go where the page finds them. */
function save(all, wanted) {
  const page = pages();
  for (const language of LANGUAGES) {
    const kept = Object.entries(all[language]).filter(([k]) => wanted.has(k)).sort(([a], [b]) => (a < b ? -1 : 1));
    writeFileSync(`locale/${language}.json`, `${JSON.stringify(Object.fromEntries(kept), null, 1)}\n`);
    const own = kept.filter(([k]) => page.has(k));
    writeFileSync(`ui/src/locale/${language}.json`, `${JSON.stringify(Object.fromEntries(own), null, 1)}\n`);
  }
}
/** The form for one may write its number as a word. */
const counted = (text) => (typeof text === 'string' ? [text] : Object.entries(text).filter(([form]) => form !== 'one').map(([, t]) => t));
/** The values a text takes, each by its number. */
function values(text) {
  let next = 0;
  return [...new Set([...text.matchAll(/%(?:(\d+)\$)?@/g)].map((m) => (m[1] ? Number(m[1]) - 1 : next++)))].sort().join();
}
function missing(all, wanted) {
  const out = [];
  for (const key of wanted.keys()) {
    const lacks = LANGUAGES.filter((l) => !all[l][key]);
    const wrong = LANGUAGES.filter((l) => all[l][key] && counted(all[l][key]).some((f) => values(f) !== values(key)));
    if (lacks.length || wrong.length) out.push({ key, lacks, wrong });
  }
  return out;
}

/** The original's texts under the key they would have here. */
function theirs(root) {
  const out = new Map();
  const keys = (s) => s.replace(/⇧⌘(?=\w$)/, 'Ctrl Shift ').replace(/⌘(?=\w$)/, 'Ctrl ');
  const norm = (s) => keys(s).replace(/%(\d+\$)?(?:lld|ld|llu|d|@)/g, '%$1@').replaceAll('%%', '%');
  const WORDS = [[/\bthis Mac\b/g, 'this PC'], [/\bMac\b/g, 'PC'], [/\bmacOS\b/g, 'Windows'], [/\bSystem Settings\b/g, 'Windows Settings']];
  for (const file of ['Tinycast/Resources/Localizable.xcstrings', 'Packages/CalculatorEngine/Sources/CalculatorEngine/Resources/Localizable.xcstrings']) {
    for (const [source, entry] of Object.entries(JSON.parse(readFileSync(join(root, file), 'utf8')).strings)) {
      // Keys that only name a place in the original show their English text.
      const key = entry.localizations?.en?.stringUnit?.value ?? source;
      const texts = {};
      for (const language of LANGUAGES) {
        const t = entry.localizations?.[language];
        if (!t || t.substitutions) continue;
        const read = (unit) => norm(unit.stringUnit.value);
        texts[language] = t.variations ? Object.fromEntries(Object.entries(t.variations.plural).map(([k, v]) => [k, read(v)])) : read(t);
      }
      if (Object.keys(texts).length < LANGUAGES.length) continue;
      const put = (k, t) => out.has(k) || out.set(k, t);
      put(norm(source), texts);
      put(norm(key), texts);
      if (/Tinycast|Mac/.test(key)) {
        let adapted = norm(key);
        for (const [from, to] of WORDS) adapted = adapted.replace(from, to);
        // Every value gets its number, and the name takes the place it has in the English.
        const parts = adapted.split(/(%@|Tinycast)/).filter((p) => p === '%@' || p === 'Tinycast');
        const place = parts.map((p, i) => [p, i + 1]);
        const names = place.filter(([p]) => p === 'Tinycast').map(([, i]) => i);
        const rest = place.filter(([p]) => p === '%@').map(([, i]) => i);
        const turn = (text) => {
          let [n, r] = [0, 0];
          const numbered = text.replace(/%(?:(\d+)\$)?@/g, (_, at) => `%${rest[at ? at - 1 : r++]}$@`);
          return numbered.replace(/Tinycast/g, () => `%${names[Math.min(n++, names.length - 1)]}$@`).replace(/\bMac\b/g, 'PC').replace(/\bmacOS\b/g, 'Windows');
        };
        const tidy = (text) => (values(text.replace(/%\d+\$@/g, '%@')) === values(text) && [...text.matchAll(/%(\d+)\$@/g)].every((m, i) => Number(m[1]) === i + 1) ? text.replace(/%\d+\$@/g, '%@') : text);
        const all = {};
        for (const [l, t] of Object.entries(texts)) all[l] = typeof t === 'string' ? tidy(turn(t)) : Object.fromEntries(Object.entries(t).map(([k, v]) => [k, tidy(turn(v))]));
        put(adapted.replaceAll('Tinycast', '%@'), all);
      }
    }
  }
  return out;
}

const [does, from] = process.argv.slice(2);
const wanted = ours();
const all = Object.fromEntries(LANGUAGES.map((l) => [l, load(l)]));
if (does === 'pull') {
  const got = theirs(from);
  for (const key of wanted.keys()) for (const l of LANGUAGES) all[l][key] ??= got.get(key)?.[l];
} else if (does === 'add') {
  for (const [key, texts] of Object.entries(JSON.parse(readFileSync(from, 'utf8')))) {
    if (!wanted.has(key)) console.error(`We never say: ${key}`);
    for (const l of LANGUAGES) if (texts[l]) all[l][key] = texts[l];
  }
} else if (does !== 'check') {
  console.error('check, pull <tinycast> or add <file.json>');
  process.exit(2);
}
if (does !== 'check') save(all, wanted);
const lacking = missing(all, wanted);
for (const { key, lacks, wrong } of lacking) console.log(JSON.stringify(key) + (wanted.get(key) ? ` (one: ${JSON.stringify(wanted.get(key))})` : '') + (lacks.length && lacks.length < 8 ? ` lacks ${lacks}` : '') + (wrong.length ? ` has other values in ${wrong}` : ''));
console.error(`${wanted.size} texts, ${lacking.length} without all their translations`);
process.exitCode = does === 'check' && lacking.length ? 1 : 0;
