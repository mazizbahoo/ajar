# Deeplinks

Every launcher row that can have a shortcut can also be run by a link, and so can a note and a one-off window size. A script,
AutoHotkey, a Stream Deck or a web page can use them:

```powershell
start "ajar://command/clipboard-history"
start "ajar://command/search-files?fallbackText=~\Downloads\"
```

**Copy Deeplink** gives the exact link with what is typed in the row's fields: Ctrl Shift C or Ctrl K on a row, a right click on any
shortcut field in Settings, or the link button beside a note in the switcher.

| Link | Does |
|---|---|
| `ajar://` | Opens the launcher |
| `ajar://search?fallbackText=2%2B2` | Opens the launcher with the text typed |
| `ajar://command/<name>` | Runs a built-in command |
| `ajar://window-command/left-half` | Runs a window command |
| `ajar://system-action/lock-screen` | Runs a system action |
| `ajar://window-size/<id>` | Applies a saved window size |
| `ajar://window-size?arguments={…}` | Applies the size in the link |
| `ajar://window-layout/<id>` | Applies a window layout |
| `ajar://window-room/<id>` | Enters a room |
| `ajar://custom-command/<id>` | Runs a custom command |
| `ajar://quicklink/<id>` | Opens a quicklink |
| `ajar://snippet/<encoded path>` | Expands a snippet |
| `ajar://note/<file name>` | Opens that note |
| `ajar://settings/<page>` | Opens Settings on a page |

Apps and Windows' own settings have no link: `start` and `ms-settings:` cover them.

## What a link can carry

- `fallbackText`: text for the target's first field.
- `arguments`: URL-encoded JSON. An object fills fields by name, a list fills them in order.
- `context`: URL-encoded JSON for the create commands: one object, or a list of them.

Malformed JSON, a nested value or a parameter over 64 KB refuses the whole link.

| Target | Takes |
|---|---|
| `search` and the search screens | `fallbackText` is typed, never run |
| `command/create-quicklink` | `context` `{name, link, openWith}` or a list; `fallbackText` is the link |
| `command/create-snippet` | `context` `{name, text, keyword}` or a list; `fallbackText` is the text |
| `command/create-note` | `context` `{text}` or `fallbackText` |
| `quicklink/<id>` | `arguments` by name; `fallbackText` fills the first required one |
| `custom-command/<id>` | `arguments` in order or by name; `fallbackText` is `$1` |
| `system-action/set-volume` | `0` to `100` as `fallbackText` or `arguments` `{volume}` |
| `window-size` | `arguments` `{width, height, anchor, x, y}`: `1200` is points, `60%` a share of the screen |

A create link never saves by itself: one object opens a filled-in editor, a list asks first.

## Asking first

A link from outside asks when it carries input, or when its target acts outside the app. **Cancel** is the default. **Always
Allow** covers that row with that exact input and nothing else; Settings › General › Deeplinks takes it back. A quicklink that
opens one of these links does not ask, because you chose it, and it can't open another quicklink.

## AutoHotkey

```autohotkey
; Hyper+V opens the clipboard history
^!+#v::Run "ajar://command/clipboard-history"
```
