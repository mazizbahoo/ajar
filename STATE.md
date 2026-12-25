# State

Reference: Tinycast `d86200b`, cloned to `/tmp/tinycast` (never committed here).

## Works
- Stage 1: launcher core, `Platform` trait with a fake and a Windows side, app state machine, palette UI, tray, hotkey,
  overlay windows, brand and token scripts, Windows CI that drives the real app and pushes to `ci-results`.
- Stage 2: the whole calculator (engine with the original's cases, card, history, exchange rates), colour card,
  dialogs with every accessory, readout pill and volume box (drawn, not used yet), clipboard history (without its
  Quick Look window), the emoji picker.

## Half done
- Stage 1: Settings and About open nothing yet; drag guides; three tray items; compact widgets; onboarding;
  launcher tests for installed apps, launcher files, settings file and scopes; `tr!` around every UI string.
- Memory asleep is not measured.

## Next step
- Read the Windows run of the last push and mark what it proves in PARITY. Then file search with its Quick Look window
  (stage 2), snippets, quicklinks, custom commands, system actions, fallbacks.

## How to check
- `cargo test --workspace --exclude ajar`, `npm run build:ui`, `node scripts/ui/shots.mjs <dir>` (after
  `cargo build -p ajar-app --bin ajar-dev`), `cargo check -p ajar --target x86_64-pc-windows-gnu --features drive`.
