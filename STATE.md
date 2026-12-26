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

## Half done
- Stage 1: Settings and About open nothing yet; drag guides; three tray items; compact widgets; onboarding;
  launcher tests for installed apps, launcher files, settings file and scopes; `tr!` around every UI string.
- Memory asleep is not measured.

## Next step
- Stage 3 is written: window commands, layouts, rooms, window switcher, menu search, Hyper Key, app uninstaller.
- Read the Windows run of the last push: hyper key test, uninstall tests, steps "a menu item is found…" (76, 77),
  "an app is uninstalled…" (78–80) and the room step (73–75). Then mark the rows that wait for it in PARITY.
- Then fallbacks (code and tests exist, verify against the original and mark), HUD action and cancel, the small stage-2 rows
  still open in PARITY, and one review each for stage 2 and stage 3.
- Running a registered app's own uninstaller is proved by a platform test on Windows, not yet through the app's screen.
- A quicklink with our own scheme is still handed to Windows; route it inside the app with the deeplinks of stage 4.

## How to check
- `cargo test --workspace --exclude ajar`, `npm run build:ui`, `node scripts/ui/shots.mjs <dir>` and `shots-files.mjs`, `shots-snippets.mjs`,
  `shots-quicklinks.mjs`, `shots-commands.mjs`, `shots-system.mjs`, `shots-rooms.mjs`, `shots-uninstall.mjs` (after
  `cargo build -p ajar-app --bin ajar-dev`), `cargo check -p ajar --target x86_64-pc-windows-gnu --features drive`.
