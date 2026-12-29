# Releasing

A tag makes a release: `.github/workflows/release.yml` builds the installer and the portable archive for x64 and ARM64,
tries each on a real Windows, signs the archives, and publishes them with their checksums. A plain version such as
`0.2.0` becomes the latest release, which the repository's page shows, betas below 1.0 included. One with a suffix, such
as `0.2.0-beta.1`, is published as a pre-release.

## Once: the key for updates

The app installs an update only when it is signed with a key that nobody but you has. Without it the workflow stops
before it builds anything.

1. Make the key, on your own computer:

   ```bash
   node scripts/release/sign.mjs --new
   ```

   `openssl genpkey -algorithm ed25519` prints the same kind of key.
2. On GitHub open **Settings › Secrets and variables › Actions**, choose **New repository secret**, name it
   `AJAR_SIGNING_KEY` and paste everything that was printed.
3. Keep a second copy where you keep passwords. Never commit it.

The public half is derived from it and built into the app. **If the key is lost or replaced, copies that are already
installed refuse every later update** and have to be installed again by hand.

## Every time

1. Raise `version` in `Cargo.toml` under `[workspace.package]`, run `cargo check` so that `Cargo.lock` follows, and
   write a section with the same number in `CHANGELOG.md`.
2. Commit, and wait until the runs called Windows and Package are green.
3. Tag that commit and push the tag:

   ```bash
   git tag v0.1.0
   ```

   ```bash
   git push origin v0.1.0
   ```

About the time of a normal run later the release is there. If a step fails nothing is published; delete the tag, fix
it, and tag again.

## What is in a release

| File | What it is |
| --- | --- |
| `Ajar-<version>-<x64 or arm64>-setup.exe` | The installer. For one user, without administrator rights. |
| `Ajar-<version>-<x64 or arm64>.zip` | The portable copy, and what installed copies update themselves from. |
| `….zip.sig` | The archive's signature: Ed25519 over its name and SHA-256, in Base64. |
| `SHA256SUMS.txt` | Checksums of the installers and archives. |

Each holds `LICENSE`, `NOTICE.md` and `THIRD-PARTY.txt`, which `scripts/release/licences.mjs` writes and which stops
the build when a library's licence isn't known to fit the AGPL.

## Windows' own signature

The programs carry no Authenticode signature, so SmartScreen shows "Windows protected your PC" until enough people have
started them. That takes a certificate in your name; with one, set `bundle.windows.signCommand` in
`src-tauri/tauri.release.conf.json`.

## winget and Scoop

The run keeps drafts of both as `winget-and-scoop-drafts`. Nothing submits them. winget takes no pre-release under a
package's ordinary name, so wait for 1.0 or use a name that ends in `.Beta`. The Scoop draft finds betas too.
