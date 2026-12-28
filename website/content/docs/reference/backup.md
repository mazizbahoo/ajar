---
title: Backup and settings file
description: Save your setup to one file, and know what never goes into it.
---

**Settings → Backup** writes the parts you tick into one `.ajar` file and brings them back, here or on another PC. The
launcher has **Export Backup** and **Import Backup** too.

> A backup is an ordinary zip and **not encrypted**. It can hold your notes and clipboard history, so keep it where you would
> keep those.

| Part | On import |
| --- | --- |
| Settings & Shortcuts, quicklinks, window management (layouts, rooms and sizes), custom commands | Replaces yours. Commands are asked about first |
| Snippets, notes, clipboard history | Added to yours |
| What the launcher learned | Replaces yours |

A summary says what came in and what didn't.

**Never included:** passwords, API keys, chats, MCP servers, quick actions, extensions and dictation models. A backup can't turn
on a feature that reads your typing, calendar, camera or microphone either.

Backups are for moving house. While Ajar is a beta, the format can change from one version to the next, and a file it doesn't
know is refused as a whole.

## Settings file

**Sync settings file** keeps your settings in `~/.config/ajar/settings.json`, or in the `data` folder of a portable copy, in both directions: change something in the app
and the file follows, save the file and the app does. It may be a link into a dotfiles repository.

```json
{
  "general": { "popToRootSeconds": 30 },
  "appearance": { "background": "translucent" }
}
```

Shortcuts are written as `"ctrl+alt+h"`, and `null` clears one. A value Ajar can't use is reported, and the rest applies.

## Where things are

| What | Where |
| --- | --- |
| Settings, notes, snippets, history | `%APPDATA%\Ajar` |
| Index, icons, models | `%LOCALAPPDATA%\io.github.mazizbahoo.ajar` |
| Everything, for a portable copy | `data`, beside the program |
| Keys and passwords | Windows Credential Manager |

Notes and snippets are plain Markdown files.
