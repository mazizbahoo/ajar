// How GitHub marks the release of a tag: node scripts/release/mark.mjs <tag>
// The sidebar of the repository shows only the latest release, so a plain version is that, also while it is a beta. One with a suffix
// stays a pre-release: the app ignores it otherwise (`newest` in crates/core/src/updates.rs).
const tag = process.argv[2] ?? '';
if (!/^v\d+\.\d+\.\d+(-[\w.]+)?$/.test(tag)) {
  console.error(`No version: "${tag}"`);
  process.exit(1);
}
console.log(tag.includes('-') ? '--prerelease' : '--latest');
