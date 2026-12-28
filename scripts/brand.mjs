// Applies brand.json and the files in brand/ everywhere the name, ids or logo appear.
// Run `npm run brand` after changing either; `npm run brand -- --check` only tells whether that is due.
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';

process.chdir(new URL('..', import.meta.url).pathname.replace(/^\/([A-Z]:)/i, '$1'));
const check = process.argv.includes('--check');
const brand = JSON.parse(readFileSync('brand.json', 'utf8'));
const stale = [];

function put(path, text) {
  if (existsSync(path) && readFileSync(path, 'utf8').replace(/\r\n/g, '\n') === text) return;
  stale.push(path);
  if (check) return;
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}
const copy = (from, to) => {
  if (existsSync(to) && readFileSync(from).equals(readFileSync(to))) return;
  // The copies are not in git, so a fresh clone makes them without calling anything stale.
  mkdirSync(dirname(to), { recursive: true });
  copyFileSync(from, to);
};
const quote = JSON.stringify;

put(
  'crates/core/src/brand.rs',
  `// Generated from brand.json by \`npm run brand\`. Do not edit.

/// The name as a literal, for \`concat!\`.
#[macro_export]
macro_rules! brand {
    () => {
        ${quote(brand.name)}
    };
}
pub const NAME: &str = ${quote(brand.name)};
pub const TAGLINE: &str = ${quote(brand.tagline)};
pub const APP_ID: &str = ${quote(brand.appId)};
pub const SCHEME: &str = ${quote(brand.urlScheme)};
pub const REPOSITORY: &str = ${quote(brand.repository)};
pub const COPYRIGHT: &str = ${quote(brand.copyright)};
`,
);
put('ui/src/brand.gen.ts', `// Generated from brand.json by \`npm run brand\`. Do not edit.\nexport const brand = ${JSON.stringify({ name: brand.name, tagline: brand.tagline, repository: brand.repository, copyright: brand.copyright, scheme: brand.urlScheme }, null, 2)} as const;\n`);
put('ui/index.html', readFileSync('ui/index.html', 'utf8').replace(/<title>.*?<\/title>/, `<title>${brand.name}</title>`));

const conf = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));
conf.productName = brand.name;
conf.identifier = brand.appId;
conf.mainBinaryName = brand.executable;
conf.bundle.icon = [`../${brand.logo.ico}`];
conf.bundle.homepage = brand.repository;
conf.bundle.copyright = brand.copyright;
conf.bundle.shortDescription = brand.tagline;
put('src-tauri/tauri.conf.json', `${JSON.stringify(conf, null, 2)}\n`);
put(
  'src-tauri/src/art.rs',
  `// Generated from brand.json by \`npm run brand\`. Do not edit.
pub const TRAY_LIGHT: &[u8] = include_bytes!(${quote(`../../${brand.logo.trayLightIco}`)});
pub const TRAY_DARK: &[u8] = include_bytes!(${quote(`../../${brand.logo.trayDarkIco}`)});
`,
);
copy(brand.logo.svg, 'ui/public/brand/logo.svg');
// The website reads brand.json itself; only its fonts and pictures have to be there as files.
put(
  'website/src/fonts.gen.css',
  `/* Generated from brand.json by \`npm run brand\`. Do not edit. */\n${Object.values(brand.websiteFonts)
    .map((font) => `@import '@fontsource-variable/${font.toLowerCase().replaceAll(' ', '-')}';`)
    .join('\n')}\n`,
);
for (const file of [brand.logo.favicon, brand.logo.appleTouch, brand.logo.png512]) copy(file, `website/public/brand/${file.split('/').pop()}`);

if (check && stale.length) {
  console.error(`Run npm run brand. Out of date: ${stale.join(', ')}`);
  process.exit(1);
}
console.log(stale.length ? `Updated ${stale.join(', ')}` : 'Everything already matches brand.json');
