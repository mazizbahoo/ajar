---
title: Quicklinks
description: Turn an address, a search, a file or a deeplink into a command that asks for what it needs.
---

A quicklink is a saved destination with a name. Turn them on under **Settings → Quicklinks**, then use **Create
Quicklink**.

| You write | It opens |
| --- | --- |
| `https://…`, `github.com/user/repo` | A web page |
| `~\Notes`, `C:\Work`, `file://…` | A file or folder |
| `\\server\share`, `smb:`, `ftp:` | A place on the network |
| `spotify:`, `mailto:`, `ms-settings:` | The app that handles it |

## Placeholders

They are the same as in [snippets](/docs/features/snippets):

```text
https://google.com/search?q={argument}
https://github.com/search?q={argument name="Repository"}
https://translate.google.com/?text={selection}
~\Notes\{date format="yyyy-MM-dd"}.md
```

What goes into an address is encoded for you. Add `| raw` inside the braces to have it left alone.

When a selected quicklink needs values, fields appear in the search bar. [[Tab]] moves through them, and [[Enter]] opens
the link or moves to the first one still missing. A link with `{selection}` opens only if something is selected.

**Pass selected text as argument** fills the first field with your selection when you use the quicklink's own shortcut.

## Search Quicklinks

| Action | Shortcut |
| --- | --- |
| Open | [[Enter]] |
| Open With Default App, if the quicklink opens in an app you chose | [[Ctrl Enter]] |
| Copy Link | [[Ctrl Alt Shift C]] |
| Edit | [[Ctrl E]] |
| Duplicate | [[Ctrl D]] |
| Pin or unpin | [[Ctrl .]] |
| Show in Explorer | [[Ctrl F]] |
| Delete | [[Ctrl Alt X]] |

Pinned quicklinks lead their section. Every quicklink with an `{argument}` is also a
[fallback](/docs/launcher/fallbacks). **Show in root search** keeps one out of the launcher but in this list.

## Import and export

Both use a JSON file you can write by hand; only `name` and `link` are needed. One that you already have, by name or by
link, is skipped.

```json
{ "version": 1, "quicklinks": [{ "name": "GitHub", "link": "https://github.com/search?q={argument}" }] }
```

## Power Automate

Windows gives other apps no list of your flows. A flow's **run link** (`ms-powerautomate:…`) works as a quicklink, and
then has a name, an alias and a shortcut like everything else.
