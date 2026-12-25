# State

Reference: Tinycast `d86200b`, cloned to `/tmp/tinycast` (never committed here).

## Works
- Stage 1: launcher core, `Platform` trait with a fake and a Windows side, app state machine, palette UI, tray, hotkey,
  overlay windows, brand and token scripts, Windows CI that drives the real app and pushes to `ci-results`.
- Stage 2: the whole calculator (engine with the original's cases, card, history, exchange rates), colour card,
  dialogs with every accessory, readout pill and volume box (drawn, not used yet), clipboard history, the emoji picker,
  file search with previews and the Quick Look window, snippets with keywords, browser and editor,
  quicklinks with argument fields in the header, editor, import and export (Windows run pending).

## Half done
- Stage 1: Settings and About open nothing yet; drag guides; three tray items; compact widgets; onboarding;
  launcher tests for installed apps, launcher files, settings file and scopes; `tr!` around every UI string.
- Memory asleep is not measured.

## Next step
- Read the Windows run of the last push and mark what it proves in PARITY (quicklink opening, import and export,
  C-import/export-quicklinks, S-quicklinkOpensNewWindow, clipboard pictures and dragging out).
- Then custom commands (reuse `strip.rs`, the form's `rows` layout and `Choose`), system actions, fallbacks, HUD wiring.
- A quicklink with our own scheme is still handed to Windows; route it inside the app with the deeplinks of stage 4.

## How to check
- `cargo test --workspace --exclude ajar`, `npm run build:ui`, `node scripts/ui/shots.mjs <dir>` and `shots-files.mjs`, `shots-snippets.mjs`,
  `shots-quicklinks.mjs` (after
  `cargo build -p ajar-app --bin ajar-dev`), `cargo check -p ajar --target x86_64-pc-windows-gnu --features drive`.
