---
title: App launcher
description: One search across everything Ajar knows, and how it puts the results in order.
---

One search covers apps, Windows Settings, commands, quicklinks, snippets, system actions, window commands, layouts and
rooms, quick actions, extensions and upcoming meetings. [[Enter]] opens the selection, [[Ctrl K]] shows the rest.

## With nothing typed

[Widgets](/docs/launcher/widgets) come first if you have any, then [favorites](/docs/launcher/favorites), meetings,
**Suggestions** and a section for every kind of entry. Within a section, what you open most comes first.

Suggestions are up to five entries: apps you just installed, what you use often and, while Ajar knows little about you, a
few commands. **Settings → General → Search → Show suggestions** hides them.

## When you type

Everything merges into **Results**, best match first. Around them can appear:

- a [calculator](/docs/features/calculator) card, for sums, units, money and times
- a color card, when you paste something like `#FF5733`
- **Open in Browser**, for a web address
- **Files**, when [File Search](/docs/features/file-search) shows them in the launcher
- **Use "…" with…**, which sends your text elsewhere. See [Fallbacks](/docs/launcher/fallbacks)

Type a section's name, such as `Snippets` or `win`, to list all of it.

## What matches

An exact match beats the start of a name, that beats the start of a word, then come letters inside a word and scattered
ones. An exact [alias](/docs/launcher/aliases) always wins. Apps are also found by their English name on a Windows in
another language, and names in other scripts by their Latin spelling: `微信` by `weixin`.

**Settings → General → Search → Search sensitivity** sets how loose a match may be.

## It learns

Ajar remembers what you pick for a search and moves it up. Pick Outlook for `out` a few times and `o` finds it too.
**Reset Ranking** in the actions menu forgets one entry, **Learned ranking → Reset…** in Settings all of them. The record
stays on your PC.

## Where apps come from

The Start menu, with the Microsoft Store's apps. **Settings → Applications → Search Scopes** adds folders and single
programs; a folder is searched one level deep.

If an app is installed more than once, its version or folder tells the copies apart.

## Actions on an app

| Action | Shortcut |
| --- | --- |
| Open Application | [[Enter]] |
| Show in Explorer | [[Ctrl Enter]] |
| Add to or remove from Favorites | [[Ctrl Shift F]] |
| Hide from Search | [[Ctrl Shift H]] |
| Restart Application | [[Ctrl R]] |
| Quit Application | [[Ctrl Shift Q]] |
| Force Quit Application | [[Ctrl Alt Shift Q]] |
| [Uninstall Application](/docs/launcher/uninstall) | |

Restart and quit ask the app to close, so it can still ask you to save. An app that already runs comes to the front
instead of starting twice. You can drag an app out of the list to make a shortcut to it.

## Hide or switch off

[[Ctrl Shift H]] hides an entry from search; its shortcut, alias and favorite go on working. Tick it again in Settings to
bring it back; a quicklink or a command of your own has **Show in root search** in its editor. The switch at the top of
**Applications**, **System Settings**, **System Actions** or **Commands** turns a
whole kind off, shortcuts included.

Every app can have a [global shortcut](/docs/reference/hotkeys) under **Settings → Applications**: press it to bring the
app forward, and again to minimize it.
