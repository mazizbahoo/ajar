---
title: Commands
description: The built-in commands, and PowerShell commands of your own.
---

## Built in

A feature's commands are on that feature's page in Settings and exist while it is on. The rest are under
**Settings → Commands**: Calculator History, Define Word, Open Camera, Export Backup, Import Backup, Import from Raycast,
Manage Widgets, Check for Updates, Ajar Settings, About Ajar and Quit Ajar.

Each can be hidden from search, given an [alias](/docs/launcher/aliases) and, with few exceptions, a
[global shortcut](/docs/reference/hotkeys). Pressing the shortcut of a screen again closes it.

## Your own

Turn on **Settings → Commands → Enable custom commands**, then name a command and run it from search or by shortcut.

| Field | What it does |
| --- | --- |
| Name | What you search for. The command's text is never searched |
| Command | What PowerShell runs, such as `shutdown /l` |
| Arguments | Values to ask for first |
| Run In | The folder it starts in; your own folder if empty |
| Load shell environment | Loads your PowerShell profile. Slower to start |
| Needs confirmation | Asks first. Off unless you tick it |
| Show output | A window with everything it prints, in color, with **Stop** and **Run Again** |
| Show confirmation | A short message when it worked |

Commands run in Windows PowerShell without a window and without a time limit. One that begins with `#!` is run by the
program it names, for example `#!/usr/bin/env python`.

### Arguments

Fields for them appear beside the search field; [[Tab]] walks through them. The values reach your command as `$1`, `$2`
and so on. They are handed over as data, so `; Remove-Item *` typed into a field is only text.

### When a command isn't found

If something works in your terminal but not here, it probably lives in your profile. Turn on **Load shell environment**,
or write the program's full path. `$env:AJAR` is `1` in every run, so your profile can skip what isn't needed:

```powershell
if ($env:AJAR) { return }
```

### Backups

Custom commands are part of [backups](/docs/reference/backup), and importing any is always asked about first. They are
never synced.

## Raycast script commands

**Settings → Commands → Import Raycast Scripts** reads a folder of them and makes each a custom command. `.ps1` files are
taken as they are; others need a `#!` line and a program that Windows has. `.bat` and `.cmd` files are left out, because
they would treat an argument's text as code.
