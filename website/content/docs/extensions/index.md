---
title: Extensions
description: Run extensions made for Raycast, in the palette.
---

Ajar runs extensions from Raycast's public store, drawn with its own lists, grids and forms. Turn them on under
**Settings → Extensions**.

> **Extensions are programs by other people.** They run with your rights: they can read your files and use the network.
> Install the ones you trust.

Commands of an extension stand in the launcher and are found by the extension's name too. [[Enter]] runs the first action,
[[Ctrl K]] shows the rest, [[Esc]] goes back through the extension's own screens.

## What it takes

Every running command is one Node process, which ends when you leave the command. Ajar uses the Node 22 or newer you have, or
fetches one from nodejs.org the first time, checked against a fixed checksum.

## In the background

A command that refreshes by itself does so only after you ran it once or turned it on. **Menu bar commands** stand in the
system tray. Windows shows no text beside an icon there, so the title is its tooltip.

Next: [install](/docs/extensions/installing), [configure](/docs/extensions/customising) or see
[what works](/docs/extensions/compatibility).
