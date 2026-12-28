---
title: Deeplinks
description: Run anything in Ajar from a link, a script or a Stream Deck.
---

Almost everything that can have a shortcut can also have a link, and so can a note:

```powershell
start "ajar://command/clipboard-history"
```

**Get one** with [[Ctrl Shift C]] on a row of the launcher, or by a right click on any shortcut field in Settings.

| Link | Does |
| --- | --- |
| `ajar://` | Opens the launcher |
| `ajar://search?fallbackText=2%2B2` | Opens it with text typed |
| `ajar://command/<name>` | Runs a command |
| `ajar://window-command/left-half` | Moves the window in front |
| `ajar://system-action/lock-screen` | Runs a system action |
| `ajar://note/<file name>` | Opens a note |
| `ajar://settings/<page>` | Opens a page of Settings |

`fallbackText` fills the first field, `arguments` several (as JSON), and `context` an editor. Encode them for an address.
[All links and what they take](https://github.com/mazizbahoo/ajar/blob/main/docs/deeplinks.md).

## It asks

A link from another program asks before it runs if it carries text or does something outside Ajar. **Always Allow** remembers
that exact link; take it back under **Settings → General → Deeplinks**. A create link never saves by itself.

## AutoHotkey

```autohotkey
^!+#v::Run "ajar://command/clipboard-history"
```

Apps and Windows Settings need no link of ours: `start` and `ms-settings:` open them.
