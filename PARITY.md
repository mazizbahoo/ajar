# Parity with Tinycast d86200b

Every feature, setting, command and shortcut of the original, and where Ajar stands.

Status is one of `done`, `partial`, `impossible` or `to do`. A row is `done` only with a test or a
screenshot named in the last column. `win` in that column means it passed on Windows CI. Update rows with
`node scripts/parity.mjs set <id> <status> "<proof or reason>"`; `node scripts/parity.mjs` prints totals.

## Features

| ID | Item | Doc | Status | Proof or reason |
|---|---|---|---|---|
| F-ai-connections-and-routing | Connections and routing | ai | done | crates/core/tests/ai_routes.rs, ai_providers.rs, ai_streams.rs, crates/app/tests/ai_engines.rs, ai_settings.rs |
| F-ai-provider-interface | Provider interface | ai | done | crates/core/tests/ai_routes.rs, ai_providers.rs, ai_streams.rs, crates/app/tests/ai_engines.rs, ai_settings.rs |
| F-ai-chat-surfaces | Chat surfaces | ai | done | `crates/app/tests/chat.rs`, `scripts/ui/shots-chat.mjs` |
| F-ai-quick-ai | Quick AI | ai | done | `crates/app/tests/chat.rs`, `scripts/ui/shots-chat.mjs` |
| F-ai-ai-chat | AI Chat | ai | done | `crates/app/tests/chat.rs`, `scripts/ui/shots-chat.mjs` |
| F-ai-palette-integration | Palette integration | ai | done | crates/app/tests/chat.rs, scripts/ui/shots-chat.mjs |
| F-ai-installed-commands | Installed commands | ai | done | crates/app/tests/ai_engines.rs, crates/core/tests/ai_installed.rs, against stand-in programs |
| F-ai-plan-usage-in-the-menu-bar | Plan usage in the menu bar | ai | done | crates/app/tests/plan_usage.rs, crates/core/tests/plan_usage.rs, shots-usage.mjs; the icon itself needs a check on real hardware |
| F-ai-web-search-and-attachments | Web search and attachments | ai | done | crates/app/tests/chat.rs |
| F-ai-chat-presets | Chat presets | ai | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| F-ai-settings-and-backup-boundary | Settings and backup boundary | ai | done | crates/app/tests/ai_settings.rs, crates/core/tests/backup.rs what_lets_the_app_do_more_stays_out |
| F-apple-shortcuts-discovery | Discovery | apple-shortcuts | impossible | Shortcuts is macOS only, and Power Automate gives other apps no list of its flows. A flow's own run link works as a quicklink (DECISIONS) |
| F-apple-shortcuts-sweeping-deleted-shortcuts | Sweeping deleted shortcuts | apple-shortcuts | impossible | Shortcuts is macOS only, and Power Automate gives other apps no list of its flows. A flow's own run link works as a quicklink (DECISIONS) |
| F-apple-shortcuts-running | Running | apple-shortcuts | impossible | Shortcuts is macOS only, and Power Automate gives other apps no list of its flows. A flow's own run link works as a quicklink (DECISIONS) |
| F-apple-shortcuts-launcher-and-settings | Launcher and Settings | apple-shortcuts | impossible | Shortcuts is macOS only, and Power Automate gives other apps no list of its flows. A flow's own run link works as a quicklink (DECISIONS) |
| F-backup-inside-the-file | Inside the file | backup | done | core/tests/backup.rs, app/tests/backup.rs, shots-backup.mjs |
| F-backup-coverage-and-why-it-is-spelled-out | Coverage, and why it is spelled out | backup | done | core/tests/backup.rs, app/tests/backup.rs, shots-backup.mjs |
| F-backup-importing | Importing | backup | done | core/tests/backup.rs, app/tests/backup.rs, shots-backup.mjs |
| F-calculator-evaluation-pipeline | Evaluation pipeline | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-date-facts | Date facts | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-time-zones | Time zones | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-months-and-years | Months and years | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-timespans | Timespans | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-workdays | Workdays | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-implicit-multiplication | Implicit multiplication | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-natural-language-forms | Natural-language forms | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-ingredients | Ingredients | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-shared-amounts | Shared amounts | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-modulo | Modulo | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-currency | Currency | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-crypto | Crypto | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-the-mac-s-own-currency | The Mac's own currency | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-exchange-rates | Exchange rates | calculator | done | core/tests/currency_rates.rs; Windows run 51912801241 (live rate, PNG 07) |
| F-calculator-result-and-rendering | Result and rendering | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-number-format | Number format | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-additional-units-and-transfer-rates | Additional units and transfer rates | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-functions-and-comparisons | Functions and comparisons | calculator | done | crates/core/tests/calculator.rs |
| F-calculator-compound-prices-and-timestamps | Compound prices and timestamps | calculator | done | crates/core/tests/calculator.rs |
| F-calendar-the-pure-layer | The pure layer | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| F-calendar-finding-the-link | Finding the link | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| F-calendar-opening-it | Opening it | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| F-calendar-the-card | The card | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| F-calendar-the-chord | The chord | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| F-calendar-commands | Commands | calendar | partial | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs; Open in Calendar opens the calendar app, for none on Windows can be told to show one event |
| F-calendar-create-event | Create Event | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| F-calendar-reading-the-store | Reading the store | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs; CalDAV, iCal addresses and files stand in for the system's store |
| F-calendar-the-details-page | The details page | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| F-calendar-the-menu-bar | The menu bar | calendar | partial | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs; the title is the icon's tooltip, for the Windows tray has no room for words |
| F-calendar-auto-join-and-the-preview | Auto join and the preview | calendar | done | crates/app/tests/camera.rs, scripts/ui/shots-camera.mjs; a real camera needs a check on real hardware |
| F-calendar-settings | Settings | calendar | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| F-camera-open-camera | Open Camera and photos | camera | done | crates/app/tests/camera.rs, shots-camera.mjs; Windows run 52287053147 (PNGs 38, 39) on a test picture; a real camera needs a check on real hardware |
| F-clipboard-poll-based-capture | Poll-based capture | clipboard | done | Windows run 51840123624 (drive.log), app/tests/clipboard.rs |
| F-clipboard-store | Store | clipboard | done | tests clipboard_store.rs, app/tests/clipboard.rs; shots clip-* |
| F-clipboard-image-and-pdf-text-search | Image and PDF text search | clipboard | done | app/tests/clipboard.rs; Windows run 52287053147: pictures read, a copied PDF found by its words (PNGs 22, 27, 28) |
| F-clipboard-copy-text-from-an-image | Copy Text from an image | clipboard | done | Windows run 51844656623; app/tests/clipboard.rs |
| F-clipboard-edit-an-entry | Edit an entry | clipboard | done | tests clipboard_store.rs, app/tests/clipboard.rs; shots clip-* |
| F-clipboard-type-filter | Type filter | clipboard | done | tests clipboard_store.rs, app/tests/clipboard.rs; shots clip-* |
| F-clipboard-colours | Colours | clipboard | done | tests clipboard_store.rs, app/tests/clipboard.rs; shots clip-* |
| F-clipboard-pinned-entries | Pinned entries | clipboard | done | tests clipboard_store.rs, app/tests/clipboard.rs; shots clip-* |
| F-clipboard-referenced-files | Referenced files | clipboard | done | Windows run 51844656623; app/tests/clipboard.rs |
| F-clipboard-quick-look | Quick Look | clipboard | done | Windows run 51912801241 (PNG 28-quick-look-clipboard) |
| F-clipboard-dragging-out | Dragging out | clipboard | done | Windows run 51844656623; app/tests/clipboard.rs |
| F-clipboard-paste-sequentially | Paste Sequentially | clipboard | done | Windows run 51840123624 (drive.log), app/tests/clipboard.rs |
| F-custom-commands-ownership-and-persistence | Ownership and persistence | custom-commands | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-custom-commands-launcher-integration | Launcher integration | custom-commands | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-custom-commands-launcher-editor | Launcher editor | custom-commands | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-custom-commands-execution-contract | Execution contract | custom-commands | done | app/tests/custom_commands.rs; Windows run 51912801241 (PNGs 50-54) |
| F-custom-commands-load-shell-environment | Load shell environment | custom-commands | done | app/tests/custom_commands.rs; Windows run 52313728134: a command reads the profile only when told to, and one runs in Python |
| F-custom-commands-another-interpreter | Another interpreter | custom-commands | done | app/tests/custom_commands.rs; Windows run 52313728134: a command reads the profile only when told to, and one runs in Python |
| F-custom-commands-arguments | Arguments | custom-commands | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-custom-commands-show-output | Show output | custom-commands | done | app/tests/custom_commands.rs; Windows run 51912801241 (PNGs 50-54) |
| F-custom-commands-run-in | Run In | custom-commands | done | app/tests/custom_commands.rs; Windows run 51912801241 (PNGs 50-54) |
| F-custom-commands-icon | Icon | custom-commands | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-custom-commands-needs-confirmation | Needs confirmation | custom-commands | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-custom-commands-show-confirmation | Show confirmation | custom-commands | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-custom-commands-reporting | Reporting | custom-commands | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-custom-commands-importing-raycast-scripts | Importing Raycast scripts | custom-commands | done | app/tests/custom_commands.rs, quicklinks.rs, window_management.rs; its control: app/tests/settings.rs, shots-settings.mjs |
| F-deeplinks-links | Links | deeplinks | done | crates/core/tests/deeplink.rs, crates/app/tests/deep_links.rs; Windows run 52287053147 (PNGs 100, 101) |
| F-deeplinks-input | Input | deeplinks | done | crates/core/tests/deeplink.rs, crates/app/tests/deep_links.rs |
| F-deeplinks-consent | Consent | deeplinks | done | crates/core/tests/deeplink.rs, crates/app/tests/deep_links.rs |
| F-deeplinks-copy-deeplink | Copy Deeplink | deeplinks | done | crates/core/tests/deeplink.rs, crates/app/tests/deep_links.rs |
| F-deeplinks-focus | Focus | deeplinks | done | crates/app/tests/deep_links.rs; Windows run of b8f4242: 100-link-question, 101-link-ran |
| F-deeplinks-karabiner-elements | Karabiner-Elements | deeplinks | impossible | macOS only; docs/deeplinks.md has one for AutoHotkey |
| F-dictation-recording | Recording, its panel and shortcut | dictation | done | crates/app/tests/dictation.rs, crates/core/tests/dictation.rs, scripts/ui/shots-dictation.mjs; a real microphone needs a check on real hardware |
| F-dictation-models | Models, their download and their program | dictation | partial | crates/dictation/tests/speech.rs with real speech, crates/app/src/dictation/models.rs; Qwen 1.7B is not published in a form Windows can run |
| F-dictation-insertion | Insertion, live and at the end | dictation | done | crates/app/tests/dictation.rs, crates/core/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| F-dictation-volume | Turning other sound down | dictation | done | crates/app/tests/dictation.rs, crates/core/tests/dictation.rs, scripts/ui/shots-dictation.mjs; a real output needs a check on real hardware |
| F-dictation-chat | The microphone in AI Chat | dictation | done | crates/app/tests/dictation.rs, crates/core/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| F-dictionary-actions | Actions | dictionary | done | crates/app/tests/dictionary.rs, crates/core/tests/dictionary.rs, scripts/ui/shots-dictionary.mjs; English only, from WordNet |
| F-emoji-search | Search | emoji | done | crates/core/tests/emoji.rs, crates/app/tests/emoji.rs, scripts/ui/shots.mjs |
| F-emoji-rendering | Rendering | emoji | done | crates/core/tests/emoji.rs, crates/app/tests/emoji.rs, scripts/ui/shots.mjs |
| F-emoji-categories-pins-and-density | Categories, pins and density | emoji | done | crates/core/tests/emoji.rs, crates/app/tests/emoji.rs, scripts/ui/shots.mjs |
| F-file-search-building-the-index | Building the index | file-search | done | Windows run 51842500301; app/tests/files.rs |
| F-file-search-searching | Searching | file-search | done | Windows run 51842500301; app/tests/files.rs |
| F-file-search-live-updates | Live updates | file-search | done | Windows run 51840123624 (disk is followed, Recycle Bin), app/tests/files.rs |
| F-file-search-type-filter | Type filter | file-search | done | app/tests/files.rs; core/tests/files.rs |
| F-file-search-scopes-and-ignore-patterns | Scopes and ignore patterns | file-search | done | app/tests/files.rs; core/tests/files.rs |
| F-file-search-palette-and-actions | Palette and actions | file-search | done | Windows run 51842500301; app/tests/files.rs |
| F-file-search-quick-look | Quick Look | file-search | done | Windows run 51842500301; app/tests/files.rs |
| F-file-search-dragging-out | Dragging out | file-search | done | app launcher.rs, files.rs; Windows run 52313728134 drags both onto the desktop |
| F-file-search-in-the-launcher | In the launcher | file-search | done | app/tests/files.rs; core/tests/files.rs |
| F-file-search-invocation | Invocation | file-search | done | Windows run 51842500301; app/tests/files.rs |
| F-hotkeys-persistence | Persistence | hotkeys | done | core/tests/hotkeys.rs; app/tests/hotkeys.rs |
| F-hotkeys-modifier-only-shortcuts | Modifier-only shortcuts | hotkeys | done | core/tests/hotkeys.rs; app/tests/hotkeys.rs; seen in Windows run 51918635879 |
| F-hotkeys-double-tap-modifiers | Double-tap modifiers | hotkeys | done | core/tests/hotkeys.rs; app/tests/hotkeys.rs; seen in Windows run 51918635879 |
| F-hotkeys-the-hyper-key | The Hyper Key | hotkeys | partial | core/tests/hyper_conflicts.rs, hyper_key.rs, app/tests/settings.rs; shots-settings.mjs; the diagnostics' Windows run is pending |
| F-hotkeys-caps-lock-has-to-stop-being-caps-lock | Caps Lock has to stop being Caps Lock | hotkeys | done | core/tests/hyper_key.rs; platform test caps_lock_holds_the_chord… in Windows run 51991718953 |
| F-hotkeys-per-keyboard-remapping | Per-keyboard remapping | hotkeys | impossible | The hook swallows the key itself, so no keyboard is remapped and nothing has to be restored |
| F-hotkeys-press-tracking-reads-the-event | Press tracking reads the event | hotkeys | done | core/tests/hyper_key.rs; platform test caps_lock_holds_the_chord… in Windows run 51991718953 |
| F-hotkeys-conflicts-and-diagnostics | Conflicts and diagnostics | hotkeys | partial | core/tests/hyper_conflicts.rs, hyper_key.rs, app/tests/settings.rs; shots-settings.mjs; the diagnostics' Windows run is pending |
| F-hotkeys-secure-input | Secure Input | hotkeys | impossible | Windows has no Secure Input: its secure desktop takes the keyboard away from every program |
| F-hotkeys-is-the-notation-not-a-preference | ✦ is the notation, not a preference | hotkeys | done | core/tests/hyper_key.rs, core/tests/hotkeys.rs, app/tests/hotkeys.rs |
| F-hotkeys-include-shift-re-points-what-is-already- | Include Shift re-points what is already recorded | hotkeys | done | core/tests/hyper_key.rs, core/tests/hotkeys.rs, app/tests/hotkeys.rs |
| F-hotkeys-lifecycle | Lifecycle | hotkeys | partial | core/tests/hyper_key.rs, app/tests/hotkeys.rs; the hook coming back after the lock screen needs a check on real hardware |
| F-hotkeys-recorder | Recorder | hotkeys | done | app/tests/settings.rs; core hotkeys/capture.rs; shots-settings.mjs |
| F-icloud-sync-setup-on-a-new-mac | Setup on a new Mac | icloud-sync | done | app/tests/folder_sync.rs, shots-sync.mjs |
| F-icloud-sync-what-syncs | What syncs | icloud-sync | done | app/tests/folder_sync.rs, shots-sync.mjs |
| F-icloud-sync-cloudkit | CloudKit | icloud-sync | done | a shared folder in its place (DECISIONS); core/tests/sync_pcs.rs, sync_files.rs |
| F-launcher-search-scopes | Search scopes | launcher | done | app/tests/launcher.rs, settings.rs; shots-settings.mjs |
| F-launcher-search-fields | Search fields | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-ranking | Ranking | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-the-scorer | The scorer | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-sensitivity | Sensitivity | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-the-comparator | The comparator | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-kind-priority-and-boosts | Kind priority and boosts | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-one-fold-everywhere | One fold, everywhere | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-names-in-the-user-s-language | Names in the user's language | launcher | partial | platform/windows/apps.rs: Windows shows its own names and the English ones find the app too; needs a check on a Windows in another language |
| F-launcher-non-latin-names | Non-Latin names | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-subtitles | Subtitles | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-category-search | Category search | launcher | done | core launcher_fuzz.rs, the original's cases |
| F-launcher-contextual-commands | Contextual commands | launcher | done | app/tests/launcher.rs, files.rs, core/tests/launcher_index.rs |
| F-launcher-files | Files | launcher | done | app/tests/launcher.rs, files.rs, core/tests/launcher_index.rs |
| F-launcher-fallbacks | Fallbacks | launcher | done | launcher tests, quicklinks test, app/tests/chat.rs, scripts/ui/shots-settings.mjs; Windows run 52287053147 (PNG 40-woken) |
| F-launcher-user-aliases | User aliases | launcher | done | app/tests/launcher.rs, settings.rs; shots-settings.mjs |
| F-launcher-alternate-names | Alternate names | launcher | done | platform/windows/apps.rs: the program's file name, and a package's own name |
| F-launcher-learned-ranking | Learned ranking | launcher | done | core launcher_ranking.rs, launcher_index.rs; app launcher.rs |
| F-launcher-the-empty-list | The empty list | launcher | done | app/tests/launcher.rs, files.rs, core/tests/launcher_index.rs |
| F-launcher-suggestions | Suggestions | launcher | done | app/tests/launcher.rs, files.rs, core/tests/launcher_index.rs |
| F-launcher-system-actions | System actions | launcher | partial | app tests in system_actions.rs; Windows run 52287053147 shows appearance, volume, Bluetooth, eject, quit all (PNGs 60-65); real devices need a check on real hardware |
| F-launcher-window-commands | Window commands | launcher | done | app/tests/window_management.rs; seen in Windows run 51918635879 |
| F-launcher-window-layouts | Window layouts | launcher | done | core/tests/window_layouts.rs, app/tests/window_layouts.rs |
| F-launcher-rooms | Rooms | launcher | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| F-launcher-quicklinks | Quicklinks | launcher | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| F-launcher-apple-shortcuts | Apple Shortcuts | launcher | impossible | Shortcuts is macOS only, and Power Automate gives other apps no list of its flows. A flow's own run link works as a quicklink (DECISIONS) |
| F-launcher-extension-commands | Extension commands | launcher | done | crates/app/tests/extensions.rs, scripts/ui/shots-extensions.mjs |
| F-launcher-the-extension-screen | The extension screen | launcher | done | crates/app/tests/extensions.rs, crates/extension/host/tests/host.test.mjs, scripts/ui/shots-extensions.mjs |
| F-launcher-custom-commands | Custom commands | launcher | done | app/tests/custom_commands.rs; shots-commands.mjs |
| F-launcher-quick-actions | Quick Actions | launcher | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| F-launcher-notes-commands | Notes commands | launcher | done | crates/app/tests/notes.rs; Windows run of b8f4242: 94-note-new, 95-note-typed, 96-note-switcher |
| F-launcher-pane-owned-commands | Pane-owned commands | launcher | done | app/tests/choices.rs |
| F-launcher-navigation-commands | Navigation commands | launcher | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| F-launcher-favorites | Favorites | launcher | done | core launcher_ranking.rs, launcher_index.rs; app launcher.rs |
| F-launcher-widgets-and-the-start-of-the-results | Widgets and the start of the results | launcher | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| F-launcher-digit-slots | ⌘-digit slots | launcher | done | core launcher_ranking.rs, launcher_index.rs; app launcher.rs |
| F-launcher-hiding-one-result | Hiding one result | launcher | done | core launcher_ranking.rs, launcher_index.rs; app launcher.rs |
| F-launcher-reveal-in-finder | Reveal in Finder | launcher | done | app launcher.rs |
| F-launcher-dragging-an-application-out | Dragging an application out | launcher | done | app launcher.rs, files.rs; Windows run 52313728134 drags both onto the desktop |
| F-launcher-quitting-and-restarting-apps | Quitting and restarting apps | launcher | done | app launcher.rs |
| F-mcp-transports | Transports | mcp | done | `crates/app/tests/mcp.rs` against stand-in servers |
| F-mcp-http-oauth | HTTP OAuth | mcp | done | `crates/app/tests/mcp.rs` against stand-in servers |
| F-mcp-tool-names | Tool names | mcp | done | crates/core/tests/mcp.rs |
| F-mcp-the-loop | The loop | mcp | done | crates/app/tests/ai_engines.rs, mcp.rs |
| F-mcp-the-loop-somebody-else-runs | The loop somebody else runs | mcp | done | crates/app/tests/ai_engines.rs, mcp.rs |
| F-mcp-settings | Settings | mcp | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| F-menu-search | Menu search | menu-search | done | crates/core/tests/menu_search.rs, crates/app/tests/menu_search.rs, Windows run shot 76-menus |
| F-navigation-recency-without-a-private-symbol | Recency without a private symbol | navigation | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| F-navigation-the-sweep | The sweep | navigation | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| F-navigation-stepping-with-the-shortcut | Stepping with the shortcut | navigation | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| F-navigation-raising | Raising | navigation | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| F-navigation-the-k-menu | The ⌘K menu | navigation | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| F-notes-storage-and-identity | Storage and identity | notes | done | The original's cases in crates/core/tests/notes.rs; crates/app/tests/notes.rs |
| F-notes-derived-titles | Derived titles | notes | done | The original's cases in crates/core/tests/notes.rs; crates/app/tests/notes.rs |
| F-notes-ownership-and-enablement | Ownership and enablement | notes | done | The original's cases in crates/core/tests/notes.rs; crates/app/tests/notes.rs |
| F-notes-commands-switcher-and-window | Commands, switcher, and window | notes | done | crates/app/tests/notes.rs; Windows run of b8f4242: 94-note-new, 95-note-typed, 96-note-switcher |
| F-notes-editor | Editor | notes | partial | scripts/ui/shots-notes.mjs types, undoes, composes and saves in Chrome; undo is lost when the window closes |
| F-notes-parsing | Parsing | notes | done | The original's cases in ui/tests/notes.test.ts |
| F-notes-rendering | Rendering | notes | done | scripts/ui/shots-notes.mjs: tour, bar, headings; ui/tests/notes.test.ts |
| F-notes-block-drawing | Block drawing | notes | done | scripts/ui/shots-notes.mjs: tour, bar, headings; ui/tests/notes.test.ts |
| F-notes-editing | Editing | notes | done | The original's cases in ui/tests/notes.test.ts |
| F-notes-the-formatting-bar | The formatting bar | notes | done | scripts/ui/shots-notes.mjs: tour, bar, headings; ui/tests/notes.test.ts |
| F-notes-the-setting | The setting | notes | done | crates/app/tests/notes.rs, crates/app/tests/settings.rs |
| F-notes-autosave | Autosave | notes | done | The original's cases in crates/core/tests/notes.rs; crates/app/tests/notes.rs |
| F-onboarding-guide | Welcome guide and its shortcut step | onboarding | done | app/tests/onboarding.rs; shots-onboarding.mjs; Windows run of b8f4242: 00-guide, 00-guide-shortcut |
| F-onboarding-import | Raycast import in the guide | onboarding | done | app/tests/onboarding.rs, app/tests/backup.rs; shots-onboarding.mjs (import, dark and light) |
| F-onboarding-intro | Opening animation | onboarding | done | shots-intro.mjs; Windows run 52287053147 (PNGs 00-opening) |
| F-palette-summoning | Summoning | palette | partial | app/tests/keys.rs, launcher.rs, core/tests/palette.rs; seen in the Windows runs; which display is used needs a check on real hardware with two |
| F-palette-screens | Screens | palette | done | core/tests/palette.rs, app/tests/keys.rs, scripts/ui/check-palette.mjs |
| F-palette-navigation | Navigation | palette | done | core/tests/palette.rs, app/tests/keys.rs, scripts/ui/check-palette.mjs |
| F-palette-inline-row-arguments | Inline row arguments | palette | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| F-palette-the-compact-bar | The compact bar | palette | done | core/tests/palette.rs, app/tests/launcher.rs, scripts/ui/shots.mjs; seen in Windows run 51918635879. Its list in Settings has its own rows |
| F-palette-window-placement | Window placement | palette | partial | app/tests/keys.rs, launcher.rs, core/tests/palette.rs; seen in the Windows runs; which display is used needs a check on real hardware with two |
| F-palette-drag-to-reposition | Drag to reposition | palette | done | Windows run 51991718953 steps 81–82; app/tests/settings.rs, keys.rs |
| F-palette-drop-guides-and-snapping | Drop guides and snapping | palette | done | Windows run 51991718953 steps 81–82; app/tests/settings.rs, keys.rs |
| F-palette-remembering-where-it-was-left | Remembering where it was left | palette | done | Windows run 51991718953 steps 81–82; app/tests/settings.rs, keys.rs |
| F-palette-search-field-layout | Search field layout | palette | done | scripts/ui/shots-field.mjs: same line at each size, with and without fields |
| F-palette-ime-composition | IME composition | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-text-cursor | Text cursor | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-one-menu-at-a-time | One menu at a time | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-the-menu-s-own-window | The menu's own window | palette | done | drawn inside the palette's own window (DECISIONS); app/tests/launcher.rs the_actions_menu_searches_runs_and_closes, shots |
| F-palette-menu-open-input-freeze | Menu-open input freeze | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-never-commits-the-search-field | ↵ never commits the search field | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-the-query-is-one-line | The query is one line | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-chords-onkeypress-never-sees | Chords onKeyPress never sees | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-emacs-navigation-chords | Emacs navigation chords | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-the-keyboard-belongs-to-the-search-field | The keyboard belongs to the search field | palette | done | scripts/ui/check-palette.mjs, core/tests/palette.rs |
| F-palette-focus-restoration-load-bearing | Focus restoration (load-bearing) | palette | partial | app/tests/keys.rs, launcher.rs, core/tests/palette.rs; seen in the Windows runs; which display is used needs a check on real hardware with two |
| F-quick-actions-the-actions | The actions | quick-actions | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| F-quick-actions-custom-actions | Custom actions | quick-actions | done | crates/app/tests/quick_actions.rs, crates/app/tests/folder_sync.rs, crates/core/tests/quick_actions.rs |
| F-quick-actions-translation | Translation | quick-actions | done | crates/app/tests/quick_actions.rs; the chosen model translates, for Windows has no translator apps can use |
| F-quick-actions-the-panel | The panel | quick-actions | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| F-quick-actions-reading-the-selection | Reading the selection | quick-actions | done | crates/app/tests/quick_actions.rs; Windows run 52287053147 in Notepad (PNGs 32, 33) |
| F-quick-actions-delivery | Delivery | quick-actions | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| F-quicklinks-destinations | Destinations | quicklinks | done | core/tests/quicklinks.rs |
| F-quicklinks-placeholders | Placeholders | quicklinks | done | core/tests/quicklinks.rs |
| F-quicklinks-arguments | Arguments | quicklinks | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| F-quicklinks-opening | Opening | quicklinks | done | Windows run 51844656623 (apps, files, folders); app/tests/quicklinks.rs |
| F-quicklinks-search-and-pinning | Search and pinning | quicklinks | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| F-quicklinks-search-quicklinks | Search Quicklinks | quicklinks | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| F-quicklinks-launcher-editor | Launcher editor | quicklinks | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| F-quicklinks-storage | Storage | quicklinks | done | core/tests/quicklinks.rs |
| F-quicklinks-hotkeys | Hotkeys | quicklinks | done | app/tests/custom_commands.rs, quicklinks.rs, window_management.rs; its control: app/tests/settings.rs, shots-settings.mjs |
| F-quicklinks-import-export | Import & export | quicklinks | done | Windows run 51844656623 (export); app/tests/quicklinks.rs |
| F-raycast-import-wire-format | Wire format | raycast-import | done | core/tests/raycast.rs, app/tests/backup.rs, shots-backup.mjs |
| F-raycast-import-mapping | Mapping | raycast-import | done | core/tests/raycast.rs, app/tests/backup.rs, shots-backup.mjs |
| F-settings-file-location | Location | settings-file | done | core/tests/settings_file.rs, app/tests/settings_file.rs |
| F-settings-file-sync | Sync | settings-file | done | core/tests/settings_file.rs, app/tests/settings_file.rs |
| F-settings-file-the-format | The format | settings-file | done | core/tests/settings_file.rs, app/tests/settings_file.rs |
| F-settings-file-shortcut-chords | Shortcut chords | settings-file | done | core/tests/settings_file.rs, app/tests/settings_file.rs |
| F-settings-file-launcher-items | Launcher items | settings-file | done | core/tests/settings_file.rs, app/tests/settings_file.rs |
| F-settings-file-window-management | Window management | settings-file | done | core/tests/settings_file.rs, app/tests/settings_file.rs |
| F-settings-file-adding-a-setting | Adding a setting | settings-file | done | core/tests/settings_file.rs, app/tests/settings_file.rs |
| F-snippets-storage-and-identity | Storage and identity | snippets | done | core/tests/snippets.rs |
| F-snippets-importing-from-raycast | Importing from Raycast | snippets | done | core/tests/snippets.rs |
| F-snippets-markdown-format | Markdown format | snippets | done | core/tests/snippets.rs |
| F-snippets-template-tokens | Template tokens | snippets | done | core/tests/snippets.rs |
| F-snippets-launcher-and-automatic-keywords | Launcher and automatic keywords | snippets | done | Windows run 51842500301 (keywords, selection, clipboard kept); app/tests/snippets.rs |
| F-snippets-search-snippets | Search Snippets | snippets | done | app/tests/snippets.rs; shots snippet-* |
| F-snippets-launcher-editor | Launcher editor | snippets | done | app/tests/snippets.rs; shots snippet-* |
| F-snippets-shortcuts | Shortcuts | snippets | done | app/tests/choices.rs a_snippets_shortcut_types_it_while_both_are_on; keycaps in shots snippet-* |
| F-snippets-confirmation-hud | Confirmation HUD | snippets | done | Windows run 51842500301 (keywords, selection, clipboard kept); app/tests/snippets.rs |
| F-snippets-text-delivery-and-pasteboard-safety | Text delivery and pasteboard safety | snippets | done | Windows run 51842500301 (keywords, selection, clipboard kept); app/tests/snippets.rs |
| F-snippets-external-edits-and-conflicts | External edits and conflicts | snippets | done | app/tests/snippets.rs; shots snippet-* |
| F-support-the-window | The window | support | impossible | It asks for money for the original; hidden (DECISIONS) |
| F-uninstall-attribution | Attribution | uninstall | done | core/tests/uninstall.rs, app/tests/uninstall.rs |
| F-uninstall-roots | Roots | uninstall | done | core/tests/uninstall.rs, app/tests/uninstall.rs |
| F-uninstall-locking | Locking | uninstall | done | core/tests/uninstall.rs, app/tests/uninstall.rs |
| F-uninstall-sizing | Sizing | uninstall | done | core/tests/uninstall.rs, app/tests/uninstall.rs |
| F-uninstall-the-screen | The screen | uninstall | done | Windows run 51991718953 steps 78–80; app/tests/uninstall.rs |
| F-updates-the-pill | The pill | updates | done | core updates.rs, app/tests/updates.rs, scripts/ui/shots-updates.mjs |
| F-updates-channel-and-version | Channel and version | updates | done | core updates.rs, app/tests/updates.rs, scripts/ui/shots-updates.mjs |
| F-updates-checking | Checking | updates | done | core updates.rs, app/tests/updates.rs, scripts/ui/shots-updates.mjs |
| F-updates-installing | Installing | updates | done | app/tests/updates.rs, core updates.rs; the Package run installs over a running copy |
| F-updates-releasing-into-it | Releasing into it | updates | done | crates/app/tests/updates.rs, scripts/release; Package run 52313506034 builds, installs, upgrades and removes on x64 and ARM64; the tag itself is the owner's to push |
| F-widgets-arrange-a-row | Arrange a row | widgets | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| F-widgets-keyboard-and-pointer | Keyboard and pointer | widgets | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| F-widgets-sources-and-lifetimes | Sources and lifetimes | widgets | done | crates/app/tests/widgets.rs, plan_usage.rs, chat.rs, calendar.rs, shots-widgets.mjs, shots-usage.mjs, shots-calendar.mjs |
| F-widgets-extension-lists-in-tinycast-dev | Extension lists in Tinycast Dev | widgets | impossible | Only the original's development builds have it |
| F-widgets-flight-tracker | Flight Tracker | widgets | impossible | Its flights come from a server run for the original alone (DECISIONS.md) |
| F-window-layouts-geometry | Geometry | window-layouts | done | core/tests/window_layouts.rs |
| F-window-layouts-running | Running | window-layouts | done | core/tests/window_layouts.rs, app/tests/window_layouts.rs |
| F-window-layouts-the-launch-wait | The launch wait | window-layouts | done | core/tests/window_layouts.rs, app/tests/window_layouts.rs |
| F-window-layouts-capture | Capture | window-layouts | done | app/tests/window_layouts.rs, settings.rs; core/tests/window_layout_draft.rs; shots-settings.mjs |
| F-window-layouts-the-editor | The editor | window-layouts | done | scripts/ui/shots-settings.mjs layout-editor*; app/tests/settings.rs a_layout_is_put_together_in_its_editor |
| F-window-management-coordinate-space | Coordinate space | window-management | done | app/tests/window_management.rs; seen in Windows run 51918635879 |
| F-window-management-geometry | Geometry | window-management | done | core/tests/window_commands.rs, app/tests/window_management.rs |
| F-window-management-custom-sizes | Custom sizes | window-management | done | core/tests/window_sizes.rs, app/tests/window_management.rs, settings.rs; shots-settings.mjs |
| F-window-management-cycling-and-restore | Cycling and Restore | window-management | done | core/tests/window_commands.rs, app/tests/window_management.rs |
| F-window-management-choosing-a-target | Choosing a target | window-management | done | app/tests/window_management.rs; seen in Windows run 51918635879 |
| F-window-management-applying-a-placement | Applying a placement | window-management | done | app/tests/window_management.rs; seen in Windows run 51918635879 |
| F-window-management-leaving-fullscreen | Leaving fullscreen | window-management | done | app/tests/window_management.rs; seen in Windows run 51918635879 |
| F-window-management-switching-space | Switching Space | window-management | partial | app/tests/window_management.rs; awaits a Windows run |
| F-window-management-shortcut-presets | Shortcut presets | window-management | done | app/tests/custom_commands.rs, quicklinks.rs, window_management.rs; its control: app/tests/settings.rs, shots-settings.mjs |
| F-window-rooms-layouts | Layouts | window-rooms | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| F-window-rooms-the-rooms-screen | The Rooms screen | window-rooms | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| F-window-rooms-the-preview | The preview | window-rooms | done | crates/app/tests/window_rooms.rs; seen in Windows run 51921298681 (73-75) |
| F-window-rooms-entering-a-room | Entering a room | window-rooms | done | crates/app/tests/window_rooms.rs; seen in Windows run 51921298681 (73-75) |
| F-window-rooms-the-current-room | The current room | window-rooms | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |

## Settings

| ID | Item | Note | Status | Proof or reason |
|---|---|---|---|---|
| S-clipboardEnabled | clipboardEnabled | – | done | app/tests/clipboard.rs, clipboard_store.rs |
| S-clipboardTextSearchEnabled | clipboardTextSearchEnabled | – | done | app/tests/clipboard.rs, clipboard_store.rs |
| S-clipboardRetention | clipboardRetentionDays | – | done | app/tests/clipboard.rs, clipboard_store.rs |
| S-clipboardDefaultAction | clipboardDefaultAction | – | done | app/tests/clipboard.rs, clipboard_store.rs |
| S-clipboardDisabledApps | clipboardDisabledApps | – | done | app/tests/clipboard.rs, clipboard_store.rs |
| S-hyperKey | hyperKeyPhysicalKey | – | done | core/tests/hyper_key.rs, core/tests/hotkeys.rs, app/tests/hotkeys.rs |
| S-hyperKeyIncludesShift | hyperKeyIncludesShift | – | done | core/tests/hyper_key.rs, core/tests/hotkeys.rs, app/tests/hotkeys.rs |
| S-hyperKeyQuickPress | hyperKeyQuickPress | – | partial | core/tests/hyper_conflicts.rs, hyper_key.rs, app/tests/settings.rs; shots-settings.mjs; the diagnostics' Windows run is pending |
| S-hyperKeySecureInputCompatibility | hyperKeySecureInputCompatibility | – | impossible | Windows has no Secure Input; see DECISIONS.md |
| S-emojiEnabled | emojiEnabled | – | done | crates/core/tests/emoji.rs, crates/app/tests/emoji.rs, scripts/ui/shots.mjs |
| S-emojiSkinTone | emojiSkinTone | – | done | crates/core/tests/emoji.rs, crates/app/tests/emoji.rs, scripts/ui/shots.mjs |
| S-emojiGridColumns | emojiGridColumns | – | done | crates/core/tests/emoji.rs, crates/app/tests/emoji.rs, scripts/ui/shots.mjs |
| S-showInMenuBar | showInMenuBar | – | done | app/tests/settings.rs; Windows run of b8f4242, step 'settings opens…' |
| S-automaticallyCheckForUpdates | automaticallyCheckForUpdates | – | done | core updates.rs, app/tests/updates.rs, scripts/ui/shots-updates.mjs |
| S-popToRootTimeout | popToRootTimeout | – | done | app/tests/keys.rs, launcher.rs; its control: shots-settings.mjs |
| S-escapeKeyBehavior | escapeKeyBehavior | – | done | app/tests/keys.rs, launcher.rs; its control: shots-settings.mjs |
| S-appearance | appearance | – | done | app/tests/keys.rs, launcher.rs; its control: shots-settings.mjs |
| S-language | AppleLanguages | – | done | core/tests/language.rs, app/tests/language.rs; shots-language.mjs (de, fr, ja, ru) |
| S-calcNumberStyle | calculatorNumberStyle | – | done | app/tests/choices.rs |
| S-interfaceSize | interfaceSize | – | done | app/tests/keys.rs, launcher.rs; its control: shots-settings.mjs |
| S-compactMode | compactMode | – | done | app/tests/keys.rs, launcher.rs; its control: shots-settings.mjs |
| S-showWidgetsInCompactMode | showWidgetsInCompactMode | – | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| S-compactBarCommands | compactBarCommands | – | done | app/tests/settings.rs; core hotkeys/capture.rs; shots-settings.mjs |
| S-widgetLayout | widgetLayout | – | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| S-weatherPlace | weatherPlace | – | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| S-widgetFlight | widgetFlight | – | impossible | Its flights come from a server run for the original alone (DECISIONS.md) |
| S-searchScopes | launcherSearchScopes | – | done | app/tests/launcher.rs, settings.rs; shots-settings.mjs |
| S-launcherShowsSuggestions | launcherShowsSuggestions | – | done | app/tests/launcher.rs, settings.rs; shots-settings.mjs |
| S-rootSearchSensitivity | rootSearchSensitivity | – | done | app/tests/choices.rs |
| S-openOnCursorScreen | openOnCursorScreen | – | done | app/tests/keys.rs, launcher.rs; its control: shots-settings.mjs |
| S-autoSwitchInputSource | autoSwitchInputSource | – | partial | app/tests/settings.rs; the Windows run is pending |
| S-paletteDraggable | paletteDraggable | – | done | Windows run 51991718953 steps 81–82; app/tests/settings.rs, keys.rs |
| S-animationsEnabled | animationsEnabled | – | done | app/tests/choices.rs |
| S-iconStyle | iconStyle | – | impossible | Windows has no icon and widget style to follow; hidden (DECISIONS) |
| S-palettePosition | palettePosition | – | done | Windows run 51991718953 steps 81–82; app/tests/settings.rs, keys.rs |
| S-paletteExpandedCenterDisplays | paletteExpandedCenterDisplays | – | partial | app/tests/keys.rs, launcher.rs; its control comes with Settings |
| S-fileSearchEnabled | fileSearchEnabled | – | done | Windows run 51842500301; app/tests/files.rs |
| S-fileSearchScopes | fileSearchScopes | – | done | Windows run 51842500301; app/tests/files.rs |
| S-fileSearchIgnorePatterns | fileSearchIgnorePatterns | – | done | app/tests/files.rs |
| S-fileSearchRemovedDefaultPatterns | fileSearchRemovedDefaultPatterns | – | done | app/tests/files.rs |
| S-fileSearchShowInLauncher | fileSearchShowInLauncher | – | done | app/tests/files.rs; core/tests/files.rs |
| S-fileSearchIncludesHiddenFiles | fileSearchIncludesHiddenFiles | – | done | app/tests/files.rs; core/tests/files.rs |
| S-notesEnabled | notesEnabled | – | done | crates/app/tests/notes.rs, crates/app/tests/settings.rs |
| S-notesRendersMarkdown | notesRendersMarkdown | – | done | crates/app/tests/notes.rs (the_window_follows_the_settings_of_its_text), scripts/ui/shots-notes.mjs: plain, bar |
| S-notesShowsFormattingBar | notesShowsFormattingBar | – | done | crates/app/tests/notes.rs (the_window_follows_the_settings_of_its_text), scripts/ui/shots-notes.mjs: plain, bar |
| S-notesShowsInMenuBar | notesShowsInMenuBar | – | done | app/tests/choices.rs |
| S-notesFolder | notesFolder | – | done | crates/app/tests/notes.rs, crates/app/tests/settings.rs |
| S-customCommandsEnabled | customCommandsEnabled | – | done | app/tests/custom_commands.rs; shots-commands.mjs |
| S-customCommandsShowInLauncher | customCommandsShowInLauncher | – | done | app/tests/custom_commands.rs; shots-commands.mjs |
| S-snippetsEnabled | snippetsEnabled | – | done | Windows run 51842500301 (keywords, selection, clipboard kept); app/tests/snippets.rs |
| S-snippetsShowInLauncher | snippetsShowInLauncher | – | done | app/tests/snippets.rs; shots snippet-* |
| S-snippetsFolder | snippetsFolder | – | done | app/tests/snippets.rs; shots snippet-* |
| S-snippetDefaultAction | snippetDefaultAction | – | done | app/tests/snippets.rs; shots snippet-* |
| S-navigationEnabled | navigationEnabled | – | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| S-menuSearchDisabledApps | menuSearchDisabledApps | – | done | crates/core/tests/menu_search.rs, crates/app/tests/menu_search.rs, scripts/ui/shots-rooms.mjs |
| S-menuSearchShowsAppleMenu | menuSearchShowsAppleMenu | – | done | crates/core/tests/menu_search.rs, crates/app/tests/menu_search.rs, scripts/ui/shots-rooms.mjs |
| S-windowManagementEnabled | windowManagementEnabled | – | done | app/tests/window_management.rs |
| S-windowManagementShowInLauncher | windowManagementShowInLauncher | – | done | app/tests/window_management.rs |
| S-windowGap | windowManagementGap | – | done | app/tests/window_management.rs |
| S-windowCycle | windowManagementCycleMode | – | done | app/tests/window_management.rs |
| S-windowWrapsDisplays | windowManagementWrapDisplays | – | done | app/tests/window_management.rs |
| S-windowKeepsProportions | windowManagementKeepProportions | – | done | app/tests/window_management.rs |
| S-windowLayoutsShowInLauncher | windowLayoutsShowInLauncher | – | done | app/tests/window_layouts.rs a_deleted_layout_takes_its_shortcut_along_and_the_switches_hide_them_all |
| S-windowRoomsShowInLauncher | windowRoomsShowInLauncher | – | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| S-quicklinksEnabled | quicklinksEnabled | – | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| S-quicklinksShowInLauncher | quicklinksShowInLauncher | – | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| S-quicklinkOpensNewWindow | quicklinkOpensNewWindow | – | done | Windows run 51844656623 (apps, files, folders); app/tests/quicklinks.rs |
| S-quicklinkPassesSelectedText | quicklinkPassesSelectedText | – | done | app/tests/custom_commands.rs, quicklinks.rs, window_management.rs; its control: app/tests/settings.rs, shots-settings.mjs |
| S-quicklinkConfirmsBeforeDelete | quicklinkConfirmsBeforeDelete | – | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| S-appleShortcutsEnabled | appleShortcutsEnabled | – | impossible | Shortcuts is macOS only, and Power Automate gives other apps no list of its flows. A flow's own run link works as a quicklink (DECISIONS) |
| S-calendarEnabled | calendarEnabled | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-calendarShowInLauncher | calendarShowInLauncher | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-calendarLauncherLimit | calendarLauncherLimit | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-calendarSpan | calendarSpan | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-joinWindowMinutes | joinWindowMinutes | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-autoJoinMeetings | autoJoinMeetings | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-autoJoinConfirms | autoJoinConfirms | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-autoJoinNamedProvidersOnly | autoJoinNamedProvidersOnly | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-cameraPreview | cameraPreview | – | done | crates/app/tests/camera.rs, scripts/ui/shots-camera.mjs; a real camera needs a check on real hardware |
| S-meetingBrowser | meetingBrowser | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-menuBarEvents | menuBarEvents | – | partial | crates/core/tests/calendar.rs; works, but not seen on Windows yet |
| S-calendarMenuBarDisplay | calendarMenuBarDisplay | – | partial | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs; the title is the icon's tooltip, for the Windows tray has no room for words |
| S-menuBarLinkedEventsOnly | menuBarLinkedEventsOnly | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-calendarMenuBarHidesWhenEmpty | calendarMenuBarHidesWhenEmpty | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| S-hideCurrentEvent | hideCurrentEvent | – | partial | crates/core/tests/calendar.rs; works, but not seen on Windows yet |
| S-aiEnabled | aiEnabled | – | done | crates/app/tests/chat.rs |
| S-aiInstalledProviders | aiInstalledProviders | – | done | crates/core/tests/ai_routes.rs, scripts/ui/shots-ai-settings.mjs |
| S-aiConnections | aiConnections | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-aiDefaultModel | aiDefaultModel | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-aiWebSearch | aiWebSearch | – | done | crates/app/tests/chat.rs |
| S-aiChoices | aiChoices | – | done | crates/app/tests/chat.rs |
| S-aiExpandsReasoning | aiExpandsReasoning | – | done | crates/app/tests/chat.rs |
| S-aiUsageMenuBar | aiUsageMenuBar | – | done | crates/app/tests/plan_usage.rs, crates/core/tests/plan_usage.rs, shots-usage.mjs; the icon itself needs a check on real hardware |
| S-aiUsageAlerts | aiUsageAlerts | – | done | crates/app/tests/plan_usage.rs, crates/core/tests/plan_usage.rs, shots-usage.mjs; the icon itself needs a check on real hardware |
| S-aiSystemPrompt | aiSystemPrompt | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-aiSystemPromptEnabled | aiSystemPromptEnabled | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-aiRetention | aiRetentionDays | – | done | crates/core/tests/ai_routes.rs, scripts/ui/shots-ai-settings.mjs |
| S-aiOpensTo | aiOpensTo | – | done | crates/core/tests/ai_routes.rs, scripts/ui/shots-ai-settings.mjs |
| S-aiNewChatAfter | aiNewChatAfterMinutes | – | done | crates/core/tests/ai_routes.rs, scripts/ui/shots-ai-settings.mjs |
| S-aiToolRounds | aiToolRounds | – | done | crates/core/tests/ai_routes.rs, scripts/ui/shots-ai-settings.mjs |
| S-aiShownModels | aiShownModels | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-aiDisabledRoutes | aiDisabledRoutes | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-aiInstalledOverrides | aiInstalledOverrides | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-mcpEnabled | mcpEnabled | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-mcpServers | mcpServers | – | done | `crates/app/tests/ai_settings.rs`, `scripts/ui/shots-ai-settings.mjs` |
| S-quickActionsEnabled | quickActionsEnabled | – | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| S-quickActionModel | quickActionModel | – | done | crates/app/tests/quick_actions.rs, crates/app/tests/folder_sync.rs, crates/core/tests/quick_actions.rs |
| S-quickActionModelOverrides | quickActionModelOverrides | – | done | crates/app/tests/quick_actions.rs, crates/app/tests/folder_sync.rs, crates/core/tests/quick_actions.rs |
| S-quickActionPreviews | quickActionPreviews | – | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| S-quickActionInstructions | quickActionInstructions | – | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| S-quickActionLanguage | quickActionLanguage | – | done | crates/app/tests/quick_actions.rs; the chosen model translates, for Windows has no translator apps can use |
| S-extensionsEnabled | extensionsEnabled | – | done | crates/app/tests/extensions.rs, scripts/ui/shots-extension-settings.mjs |
| S-extensionDeveloperMode | extensionDeveloperMode | – | done | crates/app/tests/extensions.rs, scripts/ui/shots-extension-settings.mjs |
| S-dictationEnabled | dictationEnabled | – | done | crates/app/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| S-dictationMode | dictationMode | – | done | crates/app/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| S-dictationModel | dictationModel | – | partial | crates/app/tests/dictation.rs; three of the four models, as Qwen 1.7B is not published in a form Windows can run |
| S-dictationMicrophone | dictationMicrophone | – | done | crates/app/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| S-dictationDestination | dictationDestination | – | done | crates/app/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| S-dictationAdaptsCapitalization | dictationAdaptsCapitalization | – | done | crates/app/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| S-dictationLiveInsertion | dictationLiveInsertion | – | done | crates/app/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| S-dictationPlaysSounds | dictationPlaysSounds | – | done | crates/app/tests/dictation.rs, scripts/ui/shots-dictation.mjs |
| S-dictationIdleRelease | dictationIdleReleaseMinutes | – | done | crates/app/tests/dictation.rs an_idle_model_leaves_the_memory_after_its_minutes |
| S-dictationLanguage | dictationLanguage | – | done | crates/dictation/tests/speech.rs, scripts/ui/shots-dictation.mjs |
| S-supportReminders | supportReminders | – | impossible | It asks for money for the original; hidden (DECISIONS) |
| S-settingsFileEnabled | settingsFileEnabled | – | done | core/tests/settings_file.rs, app/tests/settings_file.rs |
| S-iCloudSyncEnabled | iCloudSyncEnabled | – | done | app/tests/folder_sync.rs, shots-sync.mjs |
| S-iCloudSyncDisabledCategories | iCloudSyncDisabledCategories | – | done | app/tests/folder_sync.rs, shots-sync.mjs |
| S-iCloudSyncOptedInCategories | iCloudSyncOptedInCategories | – | done | app/tests/folder_sync.rs, shots-sync.mjs |
| S-allowedDeepLinks | allowedDeepLinks | – | done | crates/core/tests/deeplink.rs, crates/app/tests/deep_links.rs |
| S-background | background (added by us) | – | done | Windows run 51840123624: 12 screenshots 10-*.png over theme, setting and transparency |

## Built-in commands

| ID | Item | Note | Status | Proof or reason |
|---|---|---|---|---|
| C-ai-chat | Quick AI | – | done | `crates/app/tests/chat.rs`, `scripts/ui/shots-chat.mjs` |
| C-ai-chat-window | AI Chat | – | done | `crates/app/tests/chat.rs`, `scripts/ui/shots-chat.mjs` |
| C-fix-grammar | Fix Grammar | – | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| C-rewrite | Rewrite | – | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| C-translate | Translate | – | done | crates/app/tests/quick_actions.rs; the chosen model translates, for Windows has no translator apps can use |
| C-summarize | Summarize | – | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| C-calculator-history | Calculator History | – | done | crates/app/tests/launcher.rs; scripts/ui/shots.mjs |
| C-clipboard-history | Clipboard History | – | done | Windows run 51840123624 (drive.log), app/tests/clipboard.rs |
| C-paste-sequentially | Paste Sequentially | – | done | Windows run 51846689520, app clipboard.rs |
| C-search-emoji | Search Emoji & Symbols | – | done | crates/core/tests/emoji.rs, crates/app/tests/emoji.rs, scripts/ui/shots.mjs |
| C-search-files | Search Files | – | done | Windows run 51846689520, app files.rs |
| C-search-menu-items | Search Menu Bar Items | – | done | crates/core/tests/menu_search.rs, crates/app/tests/menu_search.rs, scripts/ui/shots-rooms.mjs |
| C-switch-windows | Switch Windows | – | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| C-switch-windows-backwards | Switch Windows Backwards | – | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| C-open-camera | Open Camera | – | done | crates/app/tests/camera.rs, scripts/ui/shots-camera.mjs; a real camera needs a check on real hardware |
| C-open-in-browser | Open in Browser | – | done | app/tests/launcher.rs a_typed_address_leads_and_opens_in_the_browser |
| C-run-shell-command | Run Shell Command | – | done | app/tests/custom_commands.rs; Windows run 51912801241 (PNGs 50-54) |
| C-create-custom-command | Create Custom Command | – | done | app/tests/custom_commands.rs; shots-commands.mjs |
| C-search-custom-commands | Search Custom Commands | – | done | app/tests/custom_commands.rs; shots-commands.mjs |
| C-define | Define Word | – | done | crates/app/tests/dictionary.rs, crates/core/tests/dictionary.rs, scripts/ui/shots-dictionary.mjs; English only, from WordNet |
| C-join-next-meeting | Join Next Meeting | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| C-my-schedule | My Schedule | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| C-create-event | Create Event | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| C-copy-meeting-link | Copy Meeting Link | – | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| C-open-in-calendar | Open in Calendar | – | partial | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs; Open in Calendar opens the calendar app, for none on Windows can be told to show one event |
| C-show-notes | Show Notes | – | done | crates/app/tests/notes.rs; Windows run of b8f4242: 94-note-new, 95-note-typed, 96-note-switcher |
| C-create-note | Create Note | – | done | crates/app/tests/notes.rs; Windows run of b8f4242: 94-note-new, 95-note-typed, 96-note-switcher |
| C-search-notes | Search Notes | – | done | crates/app/tests/notes.rs; Windows run of b8f4242: 94-note-new, 95-note-typed, 96-note-switcher |
| C-create-window-layout | Create Window Layout | – | done | app/tests/window_layouts.rs, settings.rs; core/tests/window_layout_draft.rs; shots-settings.mjs |
| C-capture-window-layout | Create Layout from Current Windows | – | done | app/tests/window_layouts.rs, settings.rs; core/tests/window_layout_draft.rs; shots-settings.mjs |
| C-switch-room | Switch Room | – | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| C-create-room | Create Room | – | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| C-switch-to-previous-room | Switch to Previous Room | – | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| C-tidy-current-room | Tidy Current Room | – | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| C-create-quicklink | Create Quicklink | – | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| C-search-quicklinks | Search Quicklinks | – | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| C-import-quicklinks | Import Quicklinks | – | done | Windows run 51844656623 (export); app/tests/quicklinks.rs |
| C-export-quicklinks | Export Quicklinks | – | done | Windows run 51844656623 (export); app/tests/quicklinks.rs |
| C-search-snippets | Search Snippets | – | done | app/tests/snippets.rs; shots snippet-* |
| C-create-snippet | Create Snippet | – | done | app/tests/snippets.rs; shots snippet-* |
| C-export-settings | Export Backup | – | done | app/tests/backup.rs |
| C-import-settings | Import Backup | – | done | app/tests/backup.rs |
| C-import-from-raycast | Import from Raycast | – | done | app/tests/backup.rs |
| C-check-for-updates | Check for Updates | – | done | core updates.rs, app/tests/updates.rs, scripts/ui/shots-updates.mjs |
| C-manage-widgets | Manage Widgets | – | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| C-settings | Ajar Settings | – | done | app/tests/choices.rs |
| C-about | About Ajar | – | done | app/tests/settings.rs; shots-settings.mjs |
| C-support | Support Ajar | – | impossible | It asks for money for the original; hidden (DECISIONS) |
| C-quit | Quit Ajar | – | done | app/tests/choices.rs |

## System actions

| ID | Item | Note | Status | Proof or reason |
|---|---|---|---|---|
| A-lock-screen | Lock Screen | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-sleep | Sleep | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-sleep-displays | Sleep Displays | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-restart | Restart | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-shut-down | Shut Down | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-log-out | Log Out | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-show-screen-saver | Show Screen Saver | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-play-pause | Play / Pause | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-next-track | Next Track | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-previous-track | Previous Track | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-toggle-mute | Toggle Mute | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-toggle-microphone-mute | Toggle Microphone Mute | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-volume-up | Turn Volume Up | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-volume-down | Turn Volume Down | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-set-volume | Set Volume… | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-volume-0 | Set Volume to 0% | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-volume-25 | Set Volume to 25% | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-volume-50 | Set Volume to 50% | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-volume-75 | Set Volume to 75% | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-volume-100 | Set Volume to 100% | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-show-desktop | Show Desktop | – | done | app/tests/system_actions.rs; Windows run 52313728134 (PNG 66-desktop) |
| A-toggle-system-appearance | Toggle System Appearance | – | done | app/tests/system_actions.rs; carried out in Windows run 51918635879 |
| A-toggle-stage-manager | Toggle Stage Manager | – | impossible | Windows has no Stage Manager; hidden (DECISIONS) |
| A-open-trash | Open Trash | – | done | app/tests/system_actions.rs; Windows run 52313728134 (PNG 66-desktop) |
| A-empty-trash | Empty Trash | – | done | app/tests/system_actions.rs; the question seen in Windows run 51918635879, the work in the tests of platform/windows |
| A-eject-all-disks | Eject All Disks | – | partial | app/tests/system_actions.rs; needs a check on real hardware |
| A-toggle-hidden-files | Toggle Hidden Files | – | done | app/tests/system_actions.rs; carried out in Windows run 51918635879 |
| A-hide-all-apps-except-frontmost | Hide All Apps Except Frontmost | – | done | app/tests/system_actions.rs; carried out in Windows run 51918635879 |
| A-unhide-all-hidden-apps | Unhide All Hidden Apps | – | done | app/tests/system_actions.rs; carried out in Windows run 51918635879 |
| A-quit-all-apps | Quit All Applications | – | done | app/tests/system_actions.rs; the question seen in Windows run 51918635879, the work in the tests of platform/windows |
| A-dismiss-notifications | Dismiss Notifications | – | done | app/tests/system_actions.rs; carried out in Windows run 51918635879 |
| A-toggle-bluetooth | Toggle Bluetooth | – | partial | app/tests/system_actions.rs; needs a check on real hardware |

## Window commands

| ID | Item | Note | Status | Proof or reason |
|---|---|---|---|---|
| W-left-half | Left Half | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-right-half | Right Half | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-top-half | Top Half | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-bottom-half | Bottom Half | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-top-left-quarter | Top Left Quarter | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-top-right-quarter | Top Right Quarter | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-bottom-left-quarter | Bottom Left Quarter | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-bottom-right-quarter | Bottom Right Quarter | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-first-three-fourths | First Three Fourths | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-last-three-fourths | Last Three Fourths | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-first-third | First Third | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-center-third | Center Third | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-last-third | Last Third | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-first-two-thirds | First Two Thirds | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-last-two-thirds | Last Two Thirds | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-maximize | Maximize | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-almost-maximize | Almost Maximize | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-reasonable-size | Reasonable Size | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-maximize-height | Maximize Height | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-maximize-width | Maximize Width | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-center | Center | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-center-half | Center Half | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-center-two-thirds | Center Two Thirds | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-make-larger | Make Larger | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-make-smaller | Make Smaller | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-restore | Restore Window | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-move-left | Move Left | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-move-right | Move Right | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-move-up | Move Up | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-move-down | Move Down | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-move-to-left-edge | Move to Left Edge | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-move-to-right-edge | Move to Right Edge | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-move-to-top-edge | Move to Top Edge | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-move-to-bottom-edge | Move to Bottom Edge | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-next-display | Move to Next Display | – | partial | app/tests/window_management.rs on two made-up displays; needs a check on real hardware, as the Windows runner has one display |
| W-previous-display | Move to Previous Display | – | partial | app/tests/window_management.rs on two made-up displays; needs a check on real hardware, as the Windows runner has one display |
| W-toggle-fullscreen | Toggle Fullscreen | – | done | Geometry in core/tests/window_commands.rs and app/tests/window_management.rs; windows really placed in Windows run 51918635879 (70-left-half, 71-fullscreen) |
| W-previous-space | Switch to Previous Space | – | partial | app/tests/window_management.rs; needs a check on real hardware |
| W-next-space | Switch to Next Space | – | partial | app/tests/window_management.rs; needs a check on real hardware |

## Shortcuts

| ID | Item | Original keys | Status | Proof or reason |
|---|---|---|---|---|
| K-001 | Everywhere in the palette: Main action | return | done | app launcher.rs |
| K-002 | Everywhere in the palette: Second action | ⌘return | done | app/tests/launcher.rs ctrl_enter_chains_the_answer_and_a_clock_does_not_chain; every screen's own row below |
| K-003 | Everywhere in the palette: Actions menu | ⌘K | done | app launcher.rs |
| K-004 | Everywhere in the palette: Move the selection | ↑ ↓ | done | app keys.rs, launcher.rs; Chrome check of keys.ts |
| K-005 | Everywhere in the palette: Same as ↓ / ↑ | ⌃N / ⌃P | done | app keys.rs, launcher.rs; Chrome check of keys.ts |
| K-006 | Everywhere in the palette: Same as → / ← | ⌃F / ⌃B | done | app keys.rs, launcher.rs; Chrome check of keys.ts |
| K-007 | Everywhere in the palette: Launcher → Quick AI → clipboard, or move through fields | tab | done | app keys.rs, app/tests/chat.rs tab_asks_what_was_typed_in_the_launcher |
| K-008 | Everywhere in the palette: Clear the search, go back a screen, then close | esc | done | app keys.rs, launcher.rs; Chrome check of keys.ts |
| K-009 | Everywhere in the palette: Back to the root search from any screen | ⌘esc | done | app keys.rs, launcher.rs; Chrome check of keys.ts |
| K-010 | Everywhere in the palette: In an empty search, go back a screen | delete | done | app keys.rs, launcher.rs; Chrome check of keys.ts |
| K-011 | Everywhere in the palette: Settings | ⌘, | done | app keys.rs; Windows run 52287053147 opens Settings |
| K-012 | Everywhere in the palette: Close the window | ⌘W | done | app keys.rs, launcher.rs; Chrome check of keys.ts |
| K-013 | Launcher: Open | return | done | app launcher.rs |
| K-014 | Launcher: Show in Finder (app, setting, snippet) | ⌘return | done | app launcher.rs |
| K-015 | Launcher: Add to / Remove from Favorites | ⇧⌘F | done | app launcher.rs |
| K-016 | Launcher: Move a favorite up or down | ⌥⌘↑ / ↓ | done | app launcher.rs |
| K-017 | Launcher: Open favorite 1 to 10 | ⌘1 … ⌘0 | done | app launcher.rs |
| K-018 | Launcher: Hide from Search | ⇧⌘H | done | app launcher.rs |
| K-019 | Launcher: Restart Application (running apps only) | ⌘R | done | app launcher.rs |
| K-020 | Launcher: Quit Application (running apps only) | ⌃⇧Q | done | app launcher.rs |
| K-021 | Launcher: Edit Quicklink, Snippet or Custom Command | ⌘E | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| K-022 | Launcher: Put Answer in Search Bar (calculator) | ⌘return | done | crates/app/tests/launcher.rs; scripts/ui/shots.mjs |
| K-023 | Launcher: Copy Calculation, on a calculator card | ⇧⌘return | done | crates/app/tests/launcher.rs; scripts/ui/shots.mjs |
| K-024 | Widgets: Previous or next widget | ← / → | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| K-025 | Widgets: Return to the first result | ↓ | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| K-026 | Widgets: Previous page of the selected widget | ⇧⌘↑ | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| K-027 | Widgets: Next page of the selected widget | ⇧⌘↓ | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| K-028 | Widgets: Widen or narrow a widget in a row of 2 or 3 | ⌘+ / ⌘− | done | crates/app/tests/widgets.rs, crates/core/tests/widgets.rs, shots-widgets.mjs |
| K-029 | Quick AI: Send, or stop a reply that's streaming | return | done | crates/app/tests/chat.rs |
| K-030 | Quick AI: Attach an image, PDF or text file | ⌘V | done | crates/app/tests/chat.rs |
| K-031 | Quick AI: In an empty message box, remove the last attachment | delete | done | crates/app/tests/chat.rs |
| K-032 | Chat History: Open Chat | return | done | crates/app/tests/chat.rs |
| K-033 | Chat History: Delete Chat | ⌃X | done | crates/app/tests/chat.rs |
| K-034 | Chat History: Delete All Chats | ⌃⇧X | done | crates/app/tests/chat.rs |
| K-035 | Quick Action panel: Replace your selection | return | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| K-036 | Quick Action panel: Copy the result | ⌘C | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| K-037 | Quick Action panel: Close the panel | esc | done | crates/app/tests/quick_actions.rs, crates/core/tests/quick_actions.rs, scripts/ui/shots-quick-actions.mjs |
| K-038 | Clipboard: Paste | return | done | Windows run 51840123624 (drive.log) |
| K-039 | Clipboard: Copy to Clipboard | ⌘return | done | app/tests/clipboard.rs, emoji.rs; keys reach the core in shots |
| K-040 | Clipboard: Paste and Keep Window Open | ⌥return | done | Windows run 51842500301; app/tests/clipboard.rs |
| K-041 | Clipboard: Filter by type | ⌘P | done | app/tests/clipboard.rs, emoji.rs; keys reach the core in shots |
| K-042 | Clipboard: Pin / Unpin Entry | ⌘. | done | app/tests/clipboard.rs, emoji.rs; keys reach the core in shots |
| K-043 | Clipboard: Edit Entry | ⌘E | done | app/tests/clipboard.rs, emoji.rs; keys reach the core in shots |
| K-044 | Clipboard: Show in Finder | ⌘F | done | app/tests/clipboard.rs |
| K-045 | Clipboard: Quick Look | ⌘Y | done | Windows run 51912801241 (PNG 28-quick-look-clipboard) |
| K-046 | Clipboard: Paste pinned entry 1 to 10 | ⌘1 … ⌘0 | done | app/tests/clipboard.rs |
| K-047 | Clipboard: Delete Entry | ⌃X | done | app/tests/clipboard.rs, emoji.rs; keys reach the core in shots |
| K-048 | Clipboard: Delete All Entries | ⌃⇧X | done | Windows run 51840123624 (drive.log) |
| K-049 | Emoji: Paste | return | done | Windows run 51840123624 (drive.log) |
| K-050 | Emoji: Copy to Clipboard | ⌘return | done | app/tests/clipboard.rs, emoji.rs; keys reach the core in shots |
| K-051 | Emoji: Paste and Keep Window Open | ⌥return | done | app/tests/emoji.rs |
| K-052 | Emoji: Move through the grid, in all four directions | Arrow keys | done | crates/core/tests/emoji.rs, crates/app/tests/emoji.rs, scripts/ui/shots.mjs |
| K-053 | Calculator History: Copy Answer | return | done | crates/app/tests/launcher.rs; scripts/ui/shots.mjs |
| K-054 | Calculator History: Copy Expression, on a past entry | ⌘return | done | crates/app/tests/launcher.rs; scripts/ui/shots.mjs |
| K-055 | Calculator History: Put Answer in Search Bar, on a new calculation | ⌘return | done | crates/app/tests/launcher.rs; scripts/ui/shots.mjs |
| K-056 | Calculator History: Delete Entry | ⌃X | done | crates/app/tests/launcher.rs; scripts/ui/shots.mjs |
| K-057 | Calculator History: Delete All Entries | ⌃⇧X | done | crates/app/tests/launcher.rs; scripts/ui/shots.mjs |
| K-058 | File search: Open File / Open Folder | return | done | Windows run 51842500301; app/tests/files.rs |
| K-059 | File search: Show in Finder | ⌘return | done | app/tests/files.rs |
| K-060 | File search: Quick Look | ⌘Y | done | Windows run 51842500301; app/tests/files.rs |
| K-061 | File search: Filter by type | ⌘P | done | app/tests/files.rs; core/tests/files.rs |
| K-062 | File search: Copy File | ⇧⌘C | done | app/tests/files.rs; core/tests/files.rs |
| K-063 | File search: Paste File to … | ⇧⌘V | done | app/tests/files.rs; core/tests/files.rs |
| K-064 | File search: Copy Name | ⌥⌘C | done | app/tests/files.rs; core/tests/files.rs |
| K-065 | File search: Copy Path | ⌃⌘C | done | app/tests/files.rs; core/tests/files.rs |
| K-066 | File search: Add to Favorites / Remove from Favorites | ⇧⌘F | done | app/tests/files.rs; core/tests/files.rs |
| K-067 | File search: Move to Trash | ⌃X | done | Windows run 51842500301; app/tests/files.rs |
| K-068 | Switch Windows: Switch to Window | return | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| K-069 | Switch Windows: Minimize Window | ⌃⇧M | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| K-070 | Switch Windows: Hide Application | ⌃⇧H | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| K-071 | Switch Windows: Quit Application | ⌃⇧Q | done | crates/core/tests/window_switcher.rs, crates/app/tests/window_switcher.rs, scripts/ui/shots-rooms.mjs |
| K-072 | Quicklinks: Open Quicklink | return | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| K-073 | Quicklinks: Open With Default App | ⌘return | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| K-074 | Quicklinks: Edit Quicklink | ⌘E | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| K-075 | Quicklinks: Duplicate Quicklink | ⌘D | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| K-076 | Quicklinks: Pin / Unpin | ⌘. | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| K-077 | Quicklinks: Show in Finder | ⌘F | done | app/tests/quicklinks.rs; shots-quicklinks.mjs |
| K-078 | Quicklinks: Delete Quicklink | ⌘delete | done | app/tests/quicklinks.rs: the code answers ⌃X, not ⌘delete; here Ctrl Alt X |
| K-079 | Snippets: Paste Snippet | return | done | Windows run 51842500301 (keywords, selection, clipboard kept); app/tests/snippets.rs |
| K-080 | Snippets: Show in Finder | ⌘return | done | app/tests/snippets.rs |
| K-081 | Snippets: Edit Snippet | ⌘E | done | app/tests/snippets.rs; shots snippet-* |
| K-082 | Snippets: Create Snippet | ⌘N | done | app/tests/snippets.rs; shots snippet-* |
| K-083 | Meeting card: Join Meeting | return | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| K-084 | Meeting card: Copy Meeting Link | ⌘return | done | crates/app/tests/calendar.rs, crates/core/tests/calendar.rs and calendar_files.rs, scripts/ui/shots-calendar.mjs |
| K-085 | Uninstall: Uninstall Application | return | done | app/tests/uninstall.rs; see docs/shortcuts.md |
| K-086 | Uninstall: Select / Unselect File | ⌘return | done | app/tests/uninstall.rs; see docs/shortcuts.md |
| K-087 | Uninstall: Copy Path | ⌥⌘C | done | app/tests/uninstall.rs; see docs/shortcuts.md |
| K-088 | Uninstall: Show in Finder | ⇧⌘O | done | app/tests/uninstall.rs; see docs/shortcuts.md |
| K-089 | Uninstall: Show Info in Finder | ⇧⌘I | done | app/tests/uninstall.rs; see docs/shortcuts.md |
| K-090 | Notes window: Create a note | ⌘N | done | scripts/ui/shots-notes.mjs presses it; app/tests/notes.rs |
| K-091 | Notes window: Open the switcher | ⌘P | done | crates/app/tests/notes.rs; pressed in the Windows run of b8f4242 |
| K-092 | Notes window: Open the Notes folder | ⌘O | done | scripts/ui/shots-notes.mjs presses it; app/tests/notes.rs |
| K-093 | Notes window: Hide the window | ⌘W | done | crates/app/tests/notes.rs; pressed in the Windows run of b8f4242 |
| K-094 | Notes window: Close the switcher, then hide | esc | done | crates/app/tests/notes.rs; pressed in the Windows run of b8f4242 |
| K-095 | Notes window: Move the selected note to Trash | ⌘delete | done | scripts/ui/shots-notes.mjs presses it; app/tests/notes.rs |
| K-096 | Switch Room: Enter the room | return | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| K-097 | Switch Room: Next or previous layout that fits | tab / ⇧tab | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| K-098 | Switch Room: Room actions | ⌘K | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| K-099 | Switch Room: Create a room | ⌘N | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| K-100 | Switch Room: Delete the room; its windows stay open | ⌃X | done | crates/app/tests/window_rooms.rs, crates/core/tests/window_rooms.rs, scripts/ui/shots-rooms.mjs |
| K-101 | Custom commands: Run Command | return | done | app/tests/custom_commands.rs the_screens_keys_run_edit_create_and_delete |
| K-102 | Custom commands: Create Custom Command | ⌘N | done | app/tests/custom_commands.rs the_screens_keys_run_edit_create_and_delete |
| K-103 | Custom commands: Edit Custom Command | ⌘E | done | app/tests/custom_commands.rs the_screens_keys_run_edit_create_and_delete |
| K-104 | Custom commands: Delete Custom Command | ⌃X | done | app/tests/custom_commands.rs the_screens_keys_run_edit_create_and_delete |
| K-105 | Window layout editor: Save | ⌘return | done | scripts/ui/shots-settings.mjs layout-editor*; app/tests/settings.rs a_layout_is_put_together_in_its_editor |
