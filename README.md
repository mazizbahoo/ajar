<div align="center">

<img src="brand/logo.svg" width="128" alt="The Ajar logo: a purple jar with its lid half open">

# Ajar

### Every app, already ajar.

A fast, free and open-source launcher for Windows 11.<br>
Tap the <kbd>⊞ Windows</kbd> key, type a few letters, and you are there.

[![Beta](https://img.shields.io/badge/beta-v0.1.0-7C3AED?style=flat-square)](https://github.com/mazizbahoo/ajar/releases)
[![Windows 11](https://img.shields.io/badge/Windows_11-x64_%C2%B7_ARM64-4C2596?style=flat-square)](#download)
[![Licence](https://img.shields.io/badge/licence-AGPL--3.0-4C2596?style=flat-square)](LICENSE)
![No account, no telemetry](https://img.shields.io/badge/account_%C2%B7_telemetry-none-4C2596?style=flat-square)

**[Download](#download)** · **[Features](#what-it-does)** · **[Ajar and Raycast](#ajar-and-raycast)** · **[Docs](website/content/docs/index.md)** · **[Build it](#build-it-yourself)**

<img src="website/public/shots/launcher.webp" width="860" alt="The launcher over a purple wallpaper, with suggestions and applications">

</div>

## Why Ajar

<table>
<tr>
<td width="33%" valign="top">

**Everything is free**

There is no paid plan. AI chat, dictation, window layouts and sync come with it.

</td>
<td width="33%" valign="top">

**It stays on your PC**

No account, no telemetry and no server of ours. Dictation runs on your own PC, and AI can too.

</td>
<td width="33%" valign="top">

**It is there at once**

About 30 ms from the key press to the window, measured on Windows. It never goes to sleep.

</td>
</tr>
</table>

## What it does

| | |
| --- | --- |
| **Launch** | Apps, Windows Settings, system actions, your own commands and quicklinks, with favorites, aliases and widgets |
| **Clipboard history** | Text, pictures, files and colors, with search inside pictures and PDFs |
| **Files** | Search by name with previews, also right in the launcher |
| **Calculate** | Units, currencies, dates and time zones, and an English dictionary |
| **Windows** | Halves to thirds, whole layouts, rooms for projects, a switcher, and a search in any app's menus |
| **Write** | Notes in Markdown, snippets with keywords, emoji and symbols |
| **Dictation** | Speak instead of typing, in up to 30 languages |
| **AI** | Chat and quick actions with a local model, your own key, or a tool you already use, and MCP servers |
| **Day to day** | Calendar, camera, and an uninstaller that finds leftovers |
| **Yours** | Backup, Folder Sync, dark and light, clear glass or solid, nine languages |

<table>
<tr>
<td width="50%"><img src="website/public/shots/clipboard.webp" alt="The clipboard history with a picture selected and its details"><br><p align="center"><b>Clipboard history</b></p></td>
<td width="50%"><img src="website/public/shots/files.webp" alt="File search with a preview of the selected file"><br><p align="center"><b>File search</b></p></td>
</tr>
<tr>
<td width="50%"><img src="website/public/shots/widgets.webp" alt="The launcher with a row of widgets"><br><p align="center"><b>Widgets</b></p></td>
<td width="50%"><img src="website/public/shots/extension.webp" alt="An extension with a list of boats and the details of one"><br><p align="center"><b>Extensions</b></p></td>
</tr>
</table>

## Ajar and Raycast

[Raycast](https://www.raycast.com) is a polished launcher for Mac, Windows and iPhone. Ajar gives you much of what its paid plan adds
for nothing, and keeps it on your PC.

| | **Ajar** | Raycast Free | Raycast Pro |
| --- | --- | --- | --- |
| **Price** | **Free** | Free | $10 a month, or $96 a year [¹] |
| **Source code** | **Open**, AGPL-3.0 | Closed; its extensions are open [²] | Closed; its extensions are open [²] |
| **Usage statistics** | **None** | Collected anonymously [²] | Collected anonymously [²] |
| **Clipboard history** | **As long as you like** | 3 months [³] | Unlimited [³] |
| **AI with your own key or a local model** | **✓** | – [⁴] | ✓ [⁴] |
| **AI without a key of your own** | Through Codex, Claude and others you already have | – [¹] | ✓ 500 credits a month [¹] |
| **Dictation** | **✓ No limit, on your PC** | 2,000 words to try, on its servers [⁵] | ✓ No word limit, on its servers [⁵] |
| **Halves, thirds and quarters for windows** | ✓ | ✓ [¹] | ✓ [¹] |
| **Your own window layouts** | **✓** | – [¹] | ✓ [¹] |
| **Sync between PCs** | **✓ Through a folder of yours** | – [³] | ✓ Through its cloud [³] |
| **Notes** | Unlimited | Unlimited [⁶] | Unlimited [⁶] |
| **Extensions** | [32 of the 35 we tried](docs/extensions.md) work | ✓ The whole Store | ✓ The whole Store |
| **Runs on** | Windows 11 | Windows 10 and 11, Mac, iPhone | Windows 10 and 11, Mac, iPhone |
| **State** | First beta | Established | Established |

<sub>What Raycast's own pages said in December 2026: [¹] [billing], [²] [FAQ], [³] [pricing], [⁴] [usage limits], [⁵] [dictation] and [who processes it], [⁶] [changelog]. Something out of date? Please [open an issue](https://github.com/mazizbahoo/ajar/issues).</sub>

[billing]: https://manual.raycast.com/billing
[FAQ]: https://www.raycast.com/faq
[pricing]: https://www.raycast.com/pricing
[usage limits]: https://manual.raycast.com/ai/usage-limits
[dictation]: https://manual.raycast.com/ai/dictation
[who processes it]: https://manual.raycast.com/enterprise/dictation-control
[changelog]: https://www.raycast.com/changelog/windows
[¹]: https://manual.raycast.com/billing
[²]: https://www.raycast.com/faq
[³]: https://www.raycast.com/pricing
[⁴]: https://manual.raycast.com/ai/usage-limits
[⁵]: https://manual.raycast.com/ai/dictation
[⁶]: https://www.raycast.com/changelog/windows

**Raycast is the better choice** if you also want it on a Mac or iPhone, need every extension in its Store, want AI without bringing
a key or a tool of your own, or would rather not run a beta.

**Coming from Raycast?** Ajar takes over your clipboard history, snippets, quicklinks, favorites and shortcuts from its export.
[Here is how](docs/raycast-import.md).

## Download

Ajar is a **beta**. Take the newest version from the **[releases page](https://github.com/mazizbahoo/ajar/releases)**:

| | Most PCs | ARM, such as Snapdragon |
| --- | --- | --- |
| **Installer**, needs no administrator | `…-x64-setup.exe` | `…-arm64-setup.exe` |
| **Portable**, keeps its data beside it | `…-x64.zip` | `…-arm64.zip` |

> [!NOTE]
> Ajar has no Windows certificate yet, so SmartScreen warns before the first start. Choose **More info**, then **Run anyway**.
> `SHA256SUMS.txt` on the same page lets you check the download first.

**First steps:** tap <kbd>⊞ Windows</kbd> and type. <kbd>Ctrl</kbd> <kbd>K</kbd> shows what else you can do with a result. Another
shortcut, or Start back on its key? **Settings → General → Show Launcher**.

## Privacy

- **No account, no telemetry.** Nothing about you or how you use Ajar is sent to us.
- **Off means off.** A feature you don't turn on neither scans, listens nor goes online. File search is on from the start and stays on
  your PC; the check for updates is on too, and has its own switch.
- **Keys in a safe place.** API keys are kept in the Windows Credential Manager, never in settings, logs or backups.

## Good to know

- The blur is a still picture of what was behind Ajar when it opened.
- While a program that runs as administrator is in front, Windows keeps its keys from Ajar, and the Windows key opens Start.
- Ajar uses about 150 MB of memory while it waits, so that it opens at once.

[REPORT.md](REPORT.md) has everything that was measured and every known gap, and [PARITY.md](PARITY.md) each feature of the original with the
test that proves it.

## Build it yourself

<details>
<summary>You need Windows 11, <a href="https://rustup.rs">Rust</a> and <a href="https://nodejs.org">Node 22</a></summary>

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

</details>

## Credits and licence

Based on [tinycast](https://github.com/abue-ammar/tinycast) by abue-ammar. Ajar is an unofficial Windows port, written in Rust in
2026, and is not affiliated with tinycast or Raycast.

Copyright (C) 2026 Muhammad Aziz Bahoo. [AGPL-3.0-or-later](LICENSE). [NOTICE.md](NOTICE.md) lists the work of others that Ajar includes.
