<img src="brand/logo.svg" width="96" alt="">

# Ajar

**Every app, already ajar.** A launcher for Windows 11: press <kbd>Alt</kbd> <kbd>Space</kbd>, type a few letters, and you are
there.

![The clipboard history](website/public/shots/clipboard.webp)

**Ajar is an unofficial port based on Tinycast**, the open-source macOS launcher. It was changed in 2026 to run on Windows. It is
not made, endorsed or supported by the author of Tinycast, whom [NOTICE.md](NOTICE.md) credits.

## Get it

Ajar is a **beta**. The [releases page](https://github.com/mazizbahoo/ajar/releases) has an installer, which needs no administrator, and a
portable zip, both for x64 and ARM64. They aren't signed with a Windows certificate yet, so SmartScreen warns before the first
start: choose **More info**, then **Run anyway**.

## What it does

- **Launcher**: apps, Windows Settings, system actions, your own commands and quicklinks, favorites, aliases, fallbacks and widgets
- **Calculator** with units, currencies, dates and time zones, and an English **dictionary**
- **Clipboard history** with pictures, files and colors, and search inside pictures and PDFs
- **Windows**: halves to thirds, whole layouts, rooms for projects, a switcher and a search in any app's menus
- **Notes, snippets, file search, emoji, calendar, camera** and an **uninstaller** that finds leftovers
- **Dictation** on your own PC, **AI chat and quick actions** with a local model or your own key, and MCP servers
- **Extensions** made for Raycast: [32 of the 35 we tried](docs/extensions.md) work
- **Backup, folder sync** and signed updates

No account and no telemetry. A feature you don't turn on neither scans, listens nor goes online; the check for updates is on and
has its own switch.

The [docs](website/content/docs/index.md) explain each part. [PARITY.md](PARITY.md) lists every feature of the original with the test
that proves it, and [REPORT.md](REPORT.md) what was measured and what still needs a real PC.

## Build

You need Windows 11, [Rust](https://rustup.rs) and [Node 22](https://nodejs.org).

```powershell
npm ci
npm run speech        # fetches the library for Dictation
npm run build:ui
npm run build:host    # the host for extensions
cargo build --release -p ajar --features custom-protocol
cargo build --release -p ajar-dictation
```

`node scripts/release/build.mjs x64` makes the installer and the zip. A copy you build never looks for updates.

On any system, `npm run build:ui` and `npm run dev:core` show the interface in a browser, against a made-up computer.

| To | Run |
| --- | --- |
| test the core | `cargo test --workspace --exclude ajar` |
| test the interface and the extension host | `npm run test:ui` and `npm run test:host` |
| drive the real app on Windows | `node scripts/windows/drive.mjs` |
| build the website | `npm run build:demo`, then `npm ci` and `npm run build` in `website` |
| change the name, logo or colours | edit `brand.json`, then `npm run brand` |

[DECISIONS.md](DECISIONS.md) tells where Windows made us differ, and [docs/releasing.md](docs/releasing.md) how a version is published.

## Licence

Copyright (C) 2026 mazizbahoo. [AGPL-3.0-or-later](LICENSE). [NOTICE.md](NOTICE.md) lists the work of others that Ajar includes.
