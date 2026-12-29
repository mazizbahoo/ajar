// How a release is marked on GitHub: node --test scripts/release/mark.test.mjs
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const mark = (tag) => execFileSync(process.execPath, [fileURLToPath(new URL('mark.mjs', import.meta.url)), tag], { encoding: 'utf8', stdio: 'pipe' }).trim();

test('a plain version is the latest release, betas below 1.0 included', () => {
  for (const tag of ['v0.1.1', 'v0.2.0', 'v1.0.0', 'v1.12.3']) assert.equal(mark(tag), '--latest', tag);
});

test('a version with a suffix stays a pre-release, for the app takes it only as one', () => {
  for (const tag of ['v0.2.0-beta.1', 'v1.1.0-rc.1']) assert.equal(mark(tag), '--prerelease', tag);
});

test('anything else is refused', () => {
  for (const tag of ['', 'main', '0.2.0', 'v0.2', 'v0.2.0 x']) assert.throws(() => mark(tag), tag);
});

test('the workflow publishes with this mark', () => {
  const workflow = readFileSync(new URL('../../.github/workflows/release.yml', import.meta.url), 'utf8');
  assert.match(workflow, /mark="\$\(node scripts\/release\/mark\.mjs "\$GITHUB_REF_NAME"\)"/);
  assert.match(workflow, /gh release create .* "\$mark"$/m);
  assert.doesNotMatch(workflow, /--prerelease/);
});
