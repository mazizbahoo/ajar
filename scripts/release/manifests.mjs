// Drafts for winget and Scoop, with the checksums of a release. Nobody submits them but a person:
//   node scripts/release/manifests.mjs <SHA256SUMS.txt> <out-dir>
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [sums, out] = process.argv.slice(2);
if (!sums || !out) throw new Error('Name SHA256SUMS.txt and the folder to write to.');
const brand = JSON.parse(readFileSync(join(import.meta.dirname, '../../brand.json'), 'utf8'));
const files = readFileSync(sums, 'utf8').trim().split('\n').map((l) => l.trim().split(/\s+\*?/));
const [owner] = new URL(brand.repository).pathname.slice(1).split('/');
const version = new RegExp(`^${brand.name}-(.+)-x64\\.zip$`).exec(files.map((f) => f[1]).find((n) => n.endsWith('-x64.zip')) ?? '')?.[1];
if (!version) throw new Error(`${sums} names no x64 archive.`);
const asset = (arch, end) => {
  const name = `${brand.name}-${version}-${arch}${end}`;
  const hash = files.find((f) => f[1] === name)?.[0];
  if (!hash) throw new Error(`${sums} has no checksum of ${name}.`);
  return { url: `${brand.repository}/releases/download/v${version}/${name}`, hash };
};
const id = `${owner}.${brand.name}`;
const about = 'A launcher for Windows 11 with clipboard history, window management, notes, snippets and extensions. An unofficial port of Tinycast.';

const winget = join(out, 'winget', 'manifests', owner[0].toLowerCase(), owner, brand.name, version);
mkdirSync(winget, { recursive: true });
const yaml = (kind, file, body) =>
  writeFileSync(
    join(winget, file),
    `# yaml-language-server: $schema=https://aka.ms/winget-manifest.${kind}.1.10.0.schema.json\n\nPackageIdentifier: ${id}\nPackageVersion: ${version}\n${body}ManifestType: ${kind}\nManifestVersion: 1.10.0\n`,
  );
yaml('version', `${id}.yaml`, 'DefaultLocale: en-US\n');
yaml(
  'installer',
  `${id}.installer.yaml`,
  `InstallerType: nullsoft\nScope: user\nMinimumOSVersion: 10.0.22000.0\nUpgradeBehavior: install\nProtocols:\n- ${brand.urlScheme}\nInstallers:\n${['x64', 'arm64']
    .map((arch) => [arch, asset(arch, '-setup.exe')])
    .map(([arch, a]) => `- Architecture: ${arch}\n  InstallerUrl: ${a.url}\n  InstallerSha256: ${a.hash.toUpperCase()}\n`)
    .join('')}`,
);
yaml(
  'defaultLocale',
  `${id}.locale.en-US.yaml`,
  `PackageLocale: en-US\nPublisher: ${owner}\nPublisherUrl: https://github.com/${owner}\nPackageName: ${brand.name}\nPackageUrl: ${brand.repository}\nLicense: AGPL-3.0-or-later\nLicenseUrl: ${brand.repository}/blob/v${version}/LICENSE\nCopyright: ${brand.copyright}\nShortDescription: ${about}\nTags:\n- launcher\n- clipboard\n- window-manager\nReleaseNotesUrl: ${brand.repository}/releases/tag/v${version}\n`,
);

mkdirSync(join(out, 'scoop'), { recursive: true });
const [x64, arm64] = ['x64', 'arm64'].map((arch) => asset(arch, '.zip'));
const next = (arch) => ({ url: `${brand.repository}/releases/download/v$version/${brand.name}-$version-${arch}.zip` });
const scoop = {
  version,
  description: about,
  homepage: brand.repository,
  license: 'AGPL-3.0-or-later',
  architecture: { '64bit': x64, arm64 },
  bin: `${brand.executable}.exe`,
  shortcuts: [[`${brand.executable}.exe`, brand.name]],
  // The portable copy keeps everything there, so a new version finds it again.
  persist: 'data',
  // Not the page of the latest release, for that leaves betas out.
  checkver: { url: `${brand.repository.replace('github.com', 'api.github.com/repos')}/releases`, regex: '"tag_name":\\s*"v([\\d.]+(?:-[\\w.]+)?)"' },
  autoupdate: { architecture: { '64bit': next('x64'), arm64: next('arm64') } },
};
writeFileSync(join(out, 'scoop', `${brand.executable}.json`), `${JSON.stringify(scoop, null, 4)}\n`);
console.log(`Drafts for ${id} ${version} are in ${out}.`);
