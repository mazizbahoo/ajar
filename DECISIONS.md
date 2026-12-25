# Decisions

Two lines each: what was chosen, and why.

**Accent.** The interface keeps macOS 26 system blue from `Theme.swift`, not the Windows accent.
The brief says the original's colours stay exactly as they are; the violet stays on the icon, tray and About logo.

**One crate for app logic.** `crates/app` holds the state machine shared by the Tauri shell and a Linux dev server.
It lets the real UI run in Chrome against a fake platform, so screens can be compared without Windows.

**Preferences.** One JSON map with the original's raw keys, instead of the Windows registry.
It mirrors user defaults, keeps `settings.json` and backups compatible, and makes a portable build possible.

**Menus.** The actions menu and pop-ups are drawn inside the palette's webview, not in windows of their own.
Every extra WebView2 window costs memory and tens of milliseconds, and the menus always sit inside the panel.

**Support reminders.** The original's donation prompts and links are left out.
The brief forbids copying donation links, so a reminder would have nothing to point to.

**Placement maths.** Written with y growing downward; the original's test displays are mirrored in the tests.
Windows measures from the top left, and flipping at one boundary would only invite sign errors.

**Unset or mistyped preference.** Reads as its default instead of failing.
This is what the original gets from `UserDefaults`.
