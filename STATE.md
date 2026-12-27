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
  from Codex' server in `crates/app/src/ai`, tested against stand-ins (`crates/app/tests/ai_engines.rs`). No screen uses them yet.

## Half done
- A few sentences the Windows side builds itself may still be English. The AI texts are not translated yet.
- Folder sync: tested here with two PCs and in Chrome (`shots-sync.mjs`); its Windows step (shot 104) has not passed yet.
- Stage 1: Check for Updates in the tray (stage 7).
- Memory asleep is not measured.

## Next step
- Read the Windows run for this commit: the drive steps Settings, note, backup and folder sync hung there, for the hidden page had been frozen.
- Stage 6: MCP servers (`ajar-core::ai::mcp`, `crates/app/src/ai/mcp.rs`), then the chat state and coordinator, Quick AI, the chat window, the AI
  settings pages, Markdown and maths, plan usage, Quick Actions, dictation, calendar, camera, dictionary. `src-tauri/src/main.rs` still needs
  `--mcp-relay` (see `servers::relayed`).

## How to check
- `cargo test --workspace --exclude ajar`, `npm run build:ui`, `node scripts/ui/shots.mjs <dir>` and `shots-files.mjs`, `shots-snippets.mjs`,
  `shots-quicklinks.mjs`, `shots-commands.mjs`, `shots-system.mjs`, `shots-rooms.mjs`, `shots-uninstall.mjs`, `shots-settings.mjs`, `shots-notes.mjs`, `shots-widgets.mjs`, `shots-backup.mjs`, `shots-sync.mjs` (after
  `cargo build -p ajar-app --bin ajar-dev`), `cargo check -p ajar --target x86_64-pc-windows-gnu --features drive`.
