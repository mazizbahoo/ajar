// What a release's page says: its section of CHANGELOG.md, and which file to take: node scripts/release/notes.mjs v0.1.0
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const root = join(import.meta.dirname, '../..');
const version = process.argv[2]?.replace(/^v/, '');
const sections = readFileSync(join(root, 'CHANGELOG.md'), 'utf8').split(/^## /m).slice(1);
const section = sections.find((s) => s.split('\n')[0].trim() === version);
if (!section) throw new Error(`CHANGELOG.md has nothing about ${version}.`);
const { name } = JSON.parse(readFileSync(join(root, 'brand.json'), 'utf8'));
const file = (arch, end) => `\`${name}-${version}-${arch}${end}\``;
console.log(`${section.split('\n').slice(1).join('\n').trim()}

## Which file

| | Most PCs | ARM, such as Snapdragon |
| --- | --- | --- |
| Installer | ${file('x64', '-setup.exe')} | ${file('arm64', '-setup.exe')} |
| Portable, keeps its data in its own folder | ${file('x64', '.zip')} | ${file('arm64', '.zip')} |

\`SHA256SUMS.txt\` has the checksum of each. The \`.sig\` files are for the app itself, which checks them before it updates.`);
