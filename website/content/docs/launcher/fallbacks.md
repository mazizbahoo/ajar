---
title: Fallbacks
description: When nothing fits, pass your words on to AI, your files, the dictionary, PowerShell or a website.
---

Below every search stand a few rows under **Use "…" with…**. Each passes your text on.

| Fallback | What happens | Shown when |
| --- | --- | --- |
| Quick AI | Asks it as a question | [AI](/docs/ai) is on |
| Search Files | Opens [file search](/docs/features/file-search) with it | File Search is on |
| Run Shell Command | Runs it in PowerShell and shows what it prints | Unless you turn it off |
| Define Word | Looks it up in the [dictionary](/docs/features/dictionary) | Define Word is shown in Settings → Commands |
| A quicklink | Fills its first `{argument}` | [Quicklinks](/docs/launcher/quicklinks) are on |

**Settings → Fallbacks** sets their order and hides the ones you don't want. That choice is never part of a backup, so
nobody's file can put a command runner into your launcher.

**Open in Browser** works the other way round: it stands at the top, and only when your text looks like a web address.
