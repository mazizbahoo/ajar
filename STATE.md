# State

Reference: Tinycast `d86200b`, cloned to `/tmp/tinycast` (never committed here).

## Works
- `crates/core`: fuzzy ranking, learned usage, naming, suggestions, entries, commands, actions, favourites,
  aliases, visibility, fallbacks, launcher order, settings defaults, palette state machine, placement. Tested.
- `scripts/tokens.mjs` writes `ui/tokens.css` from `Theme.swift`. `scripts/parity.mjs` reads and sets `PARITY.md`.

## Half done
- Stage 1. No window, no UI and no Windows CI yet.

## Next step
- `crates/platform` traits and fake, `crates/app`, the UI palette, `src-tauri`, then the Windows workflow.
