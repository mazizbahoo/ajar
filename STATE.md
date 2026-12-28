# State

Reference: Tinycast `d86200b`, cloned to `/tmp/tinycast` (never committed here).

## Works
- Stage 1: launcher core, `Platform` trait with a fake and a Windows side, app state machine, palette UI, tray, hotkey,
  overlay windows, brand and token scripts, Windows CI that drives the real app and pushes to `ci-results`.
- Stage 2: the whole calculator (engine with the original's cases, card, history, exchange rates), colour card,
  dialogs with every accessory, readout pill and volume box, clipboard history, the emoji picker,
  file search with previews and the Quick Look window, snippets with keywords, browser and editor,
  quicklinks with argument fields in the header, editor, import and export,
  custom commands with their editor, output window and script import,
  system actions with their questions, volume box and set-volume dialog (Windows run pending), global shortcuts for any action (their recorder comes with Settings).

- Stage 4, so far: the Settings window with the General, launcher and everyday-tool pages, its search and history, the shortcut
  recorder, launch at login, the tray switch and the input source.

- Notes: the store, titles, search, autosave, Markdown editor, formatting bar, switcher, find, tray icon and Settings page. Tested here and
  in Chrome, and on Windows.

- Widgets: the row in the launcher and in compact search, all cards but the ones that wait for the calendar and AI, their Settings page and
  city search. Tested here and in Chrome, and on Windows.

- Deeplinks: parsing, questions, input, copying them, quicklinks of our own scheme, the registry entry. The installer must remove
  `HKCU\Software\Classes\ajar` (stage 7).

- settings.json, backups (`.ajar`) and Raycast exports: the file kept equal both ways, the commands, Settings › Backup and its report. Tested
  here and in Chrome; on Windows by shots 102–103.

- The welcome guide with the Raycast import and the opening animation; all nine interface languages (`scripts/languages.mjs check` finds texts
  that lack one, `scripts/ui/texts.mjs` finds texts that never pass the translator). The languages ran on Windows, the opening not yet.

- Stage 5: extensions. The host, sessions, store, GitHub builds, sign-in, menu bar commands and Settings page. 32 of 35 real extensions work on
  Windows (`docs/extensions.md`).

- AI, so far: providers, streams, chats and their store in `ajar-core::ai`; replies over HTTP, from Claude Code, OpenCode, Grok and Cursor, and
  from Codex' server in `crates/app/src/ai`, tested against stand-ins (`crates/app/tests/ai_engines.rs`). MCP servers over HTTP and as programs, with sign-in (`crates/app/tests/mcp.rs`). Quick AI, Chat History and
  the AI Chat window with replies as Markdown, maths and coloured code (`crates/app/tests/chat.rs`, `scripts/ui/shots-chat.mjs`); not seen on
  Windows yet.

- Quick Actions: the four and the user's own, the result panel, notes as a target, their Settings page and editors, and folder sync of presets, chats,
  actions and MCP servers. Tested here and in Chrome; the Windows steps are 32–35 in `scripts/windows/drive.mjs`.

- The dictionary (Define Word), offline and English only. Tested here and in Chrome (`shots-dictionary.mjs`).

- The calendar: CalDAV, subscribed and file calendars, the card, rows, schedule, details, form, agenda card, tray icon with its panel, joining and
  auto join. The camera: Open Camera and the look at oneself before a meeting; the page of its window holds the camera. Tested here and in Chrome
  (`shots-calendar.mjs`, `shots-camera.mjs`); the Windows steps are 36–39. A real camera needs a check on real hardware.

## Half done
- A few sentences the Windows side builds itself may still be English.
- Stage 1: Check for Updates in the tray (stage 7).

## Next step
- Read the Windows run for shots 36–40 and `memoryWarmMB`, `memoryHiddenMB`, `memoryAsleepMB` in `results.json`. The owner wants less than 100 MB:
  a hidden palette asks WebView2 for its low memory level after 10 s; next would be sleeping sooner, windows made only on demand and late loading.
- Then dictation, and the stage's review. New texts: `node scripts/languages.mjs pull /tmp/tinycast` first, then write what it names.
- Stage 7: the first release is v0.1.0, marked as a beta (a pre-release on GitHub). The author of Tinycast is named only in NOTICE.md, which the installer
  and the portable zip carry beside LICENSE (the owner agreed); the app and the website don't repeat the name.

## How to check
- `cargo test --workspace --exclude ajar`, `npm run build:ui`, `node scripts/ui/shots.mjs <dir>` and `shots-files.mjs`, `shots-snippets.mjs`,
  `shots-quicklinks.mjs`, `shots-commands.mjs`, `shots-system.mjs`, `shots-rooms.mjs`, `shots-uninstall.mjs`, `shots-settings.mjs`, `shots-notes.mjs`, `shots-widgets.mjs`, `shots-backup.mjs`, `shots-sync.mjs`, `shots-chat.mjs`, `shots-ai-settings.mjs`, `shots-usage.mjs`, `shots-quick-actions.mjs`, `shots-dictionary.mjs`, `shots-calendar.mjs`, `shots-camera.mjs` (after
  `cargo build -p ajar-app --bin ajar-dev`), `cargo check -p ajar --target x86_64-pc-windows-gnu --features drive`.
