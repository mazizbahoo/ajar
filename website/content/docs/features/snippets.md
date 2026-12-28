---
title: Snippets
description: Text you use again and again, with placeholders, expanded by name, shortcut or keyword.
---

Turn them on under **Settings → Snippets**. A question first explains how keywords work, because Ajar has to look at your
typing for them: [what exactly it sees](/docs/permissions).

**Search Snippets** lists them with a preview, **Create Snippet** starts a new one from the text you have selected.

| Action | Shortcut |
| --- | --- |
| Paste Snippet | [[Enter]] |
| Copy Snippet | [[Ctrl Enter]] |
| Edit | [[Ctrl E]] |
| Create | [[Ctrl N]] |
| Pin or unpin | [[Ctrl .]] |
| Show in Explorer | [[Ctrl F]] |
| Delete | [[Ctrl Alt X]] |

Each can have a global shortcut too.

## Keywords

Give a snippet a keyword such as `!sig`, and typing it in any app puts the snippet in its place. Upper and lower case don't
matter, and the longest match wins. If you type on, or something changed in between, your text is left alone.

Short text is typed. Longer text is pasted over a borrowed clipboard that you get back right after. Neither shows up in the
clipboard history.

## Placeholders

| Placeholder | Becomes |
| --- | --- |
| `{clipboard}` | What you copied; `offset=1` for the one before |
| `{selection}` | The text selected in the app |
| `{date}` `{time}` `{datetime}` `{day}` | Now, written the way your region does |
| `{date format="yyyy-MM-dd"}` | Now, your way |
| `{time offset="+3h +30m"}` | Another time: `m`, `h`, `d`, `M`, `y` |
| `{uuid}` | A new UUID |
| `{argument name="To"}` | What you type when asked |
| `{argument options="a, b"}` | What you pick when asked |
| `{snippet:Name}` | Another snippet |
| `{cursor}` | Where the caret goes afterwards |

Change a value on its way with `|`: `{clipboard | trim | uppercase}`. There are `uppercase`, `lowercase`, `trim`,
`percent-encode`, `json-stringify` and `raw`. A placeholder Ajar can't read stays in the text as written, so you see the
mistake.

## They are files

Every snippet is a Markdown file, in Ajar's folder or one you choose under **Snippets Folder**:

```markdown
---
name: "Meeting notes"
keyword: "!notes"
---

## {date format="EEEE, d MMMM"}

{cursor}
```

If the file changed elsewhere while you were editing, Ajar doesn't overwrite it but says so.
