---
title: Uninstall an app
description: Remove an app together with the settings and caches it would leave behind.
---

Select an app, press [[Ctrl K]] and choose **Uninstall Application**. It has no shortcut, so it can't happen by accident.
A screen lists the app and everything found that belongs to it, each with a box to tick.

| Action | Shortcut |
| --- | --- |
| Uninstall Application | [[Enter]] |
| Select or unselect the file | [[Ctrl Enter]] |
| Copy Path | [[Ctrl Alt C]] |
| Show in Explorer | [[Ctrl Shift O]] |
| Show Properties | [[Ctrl Shift I]] |

## What happens

1. Ajar asks, and closes the app if it runs.
2. **An installed app runs its own uninstaller.** That can't be undone, and the question says so.
3. Leftovers go to the **Recycle Bin**. So does an app that was only copied somewhere.

If the app is part of a larger product, Ajar says so before that product's uninstaller starts.

## What counts as a leftover

Folders in AppData (Roaming, Local and LocalLow) and ProgramData whose name matches the app's in full, also inside its
maker's folder, and shortcuts that lead to it. Rows found only by name say so.

Your own folder and your documents are never searched. Rows that Windows protects or that need an administrator are
locked. A `≥` before a size means that measuring stopped early.
