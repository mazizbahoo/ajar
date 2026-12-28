---
title: File search
description: Find files and folders as you type, from a private index on your PC.
---

It is on from the start; **Settings → File Search** turns it off. Use **Search Files**, its shortcut, or the row below any search. With
nothing typed you see what changed last.

![A search for files with a picture shown beside the list](/shots/files.webp)

Every word must be in the name, in any order: `annual report` finds `Report – annual 2026.pdf`. [[Ctrl P]] narrows the list
to folders, documents, images, audio, videos or archives.

| Action | Shortcut |
| --- | --- |
| Open | [[Enter]] |
| Show in Explorer | [[Ctrl Enter]] |
| Quick Look | [[Ctrl Y]] |
| Copy File | [[Ctrl Shift C]] |
| Paste File | [[Ctrl Shift V]] |
| Copy Name | [[Ctrl Alt C]] |
| Copy Path | [[Ctrl Alt Shift C]] |
| Add to or remove from Favorites | [[Ctrl Shift F]] |
| Move to Recycle Bin | [[Ctrl Alt X]] |

**Quick Look** shows pictures, PDFs, text, sound and film without opening an app. **Share…** opens Windows' own window for it.

Moving to the Recycle Bin doesn't ask, because you can take it back. Where Windows would delete for good, Ajar refuses.

## What is indexed

Names, places and dates, never contents. The index stays on your PC and is deleted when you turn the feature off. Files that
OneDrive keeps online are listed and not downloaded.

**Search Scopes** lists the folders, your own at first. **Ignore Patterns** leaves out what you never look for; `AppData`,
`node_modules`, `.git` and the like are there from the start. A pattern is a name, one with `*`, or a path such as
`~\Videos`.

Changes are picked up as they happen. The first index is built by a helper at low priority that ends when it is done.

**Include file results in the launcher**, on at first, adds up to five files to every search of three letters or more.
