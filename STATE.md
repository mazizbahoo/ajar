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
  system actions with their questions, volume box and set-volume dialog, global shortcuts for any action.

- Stage 4: the Settings window with the General, launcher and everyday-tool pages, its search and history, the shortcut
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

- Stage 5: extensions. The host, sessions, store, GitHub builds, sign-in, menu bar commands and Settings page. 31 of 35 real extensions work on
  Windows (`docs/extensions.md`).

- AI: providers, streams, chats and their store in `ajar-core::ai`; replies over HTTP, from Claude Code, OpenCode, Grok and Cursor, and
  from Codex' server in `crates/app/src/ai`, tested against stand-ins (`crates/app/tests/ai_engines.rs`). MCP servers over HTTP and as programs, with sign-in (`crates/app/tests/mcp.rs`). Quick AI, Chat History and
  the AI Chat window with replies as Markdown, maths and coloured code (`crates/app/tests/chat.rs`, `scripts/ui/shots-chat.mjs`), also on Windows.

- Quick Actions: the four and the user's own, the result panel, notes as a target, their Settings page and editors, and folder sync of presets, chats,
  actions and MCP servers. Tested here and in Chrome; the Windows steps are 32–35 in `scripts/windows/drive.mjs`.

- The dictionary (Define Word), offline and English only. Tested here and in Chrome (`shots-dictionary.mjs`).

- The calendar: CalDAV, subscribed and file calendars, the card, rows, schedule, details, form, agenda card, tray icon with its panel, joining and
  auto join. The camera: Open Camera and the look at oneself before a meeting; the page of its window holds the camera. Tested here and in Chrome
  (`shots-calendar.mjs`, `shots-camera.mjs`); the Windows steps are 36–39. A real camera needs a check on real hardware.

- Dictation: recording, models, live text, the chat's microphone, its Settings page. The speech program understood real speech here with all three
  models. `npm run speech` fetches the library it links. A real microphone, headset and output need a check on real hardware.

- Updates (`crates/core/src/updates.rs`, `crates/app/src/updates.rs`): found on GitHub, checked, swapped on the way out. Tested here; the pill in
  Chrome (`shots-updates.mjs`).

- Packages: `scripts/release/build.mjs` makes the installer and the portable archive, `.github/workflows/package.yml` tries both on x64 and ARM64
  (results in `package/` on `ci-results`), `release.yml` publishes a tag. `docs/releasing.md` tells the owner how.
  Ajar Beta v0.1.0 was published on 29 December 2026 from `086d1d2`. The owner then marked it as the latest release, so that GitHub shows it.

- Website (`website/`), README and `REPORT.md`. `scripts/site/check.mjs` looks for dead links, `scripts/site/shots.mjs` makes the pictures.
  The workflow `website.yml` publishes only when started by hand on `main`, once Pages is switched on.

## Half done
- Rows marked partial in PARITY.md. `REPORT.md` tells what only a real PC can show.

## Next step
1. The owner's lists from a real PC are built. The last: our own blur, the original's shapes outside Settings, Start kept shut, the jar
   landing on the logo. All seen on Windows (Pictures run 52362784472) but the last, which was checked in Chrome.
   Read the Windows and Package runs on `main` (results on `ci-results`) before giving out an installer.
2. The owner has to say whether glass and the Windows key are right on their PC.
3. The owner's own screenshots go into `website/public/shots/`, under the names there.
4. Open question of the owner's: wording and licence. 1,873 of the 2,562 English texts and most translations are the same as Tinycast's,
   and the logic was ported from its source, so Ajar is a derived work under AGPL-3.0 and the notice in NOTICE.md has to stay.
5. Publishing is the owner's: the end of `REPORT.md` has the steps.
- New texts: `node scripts/languages.mjs pull /tmp/tinycast` first, then `add`, then `check`.
