---
title: Permissions and privacy
description: What Ajar can see, what it never does, and where Windows draws the line.
---

Windows asks for no permission to paste, move windows or register shortcuts, so there is little to set up. That makes it
all the more important to say what Ajar does with what it can see.

## Apps that run as administrator

Windows keeps the keyboard and the windows of such apps away from ordinary programs. Ajar runs as an ordinary program and
never asks to be more. While an administrator's window is in front:

- pasting, snippets and moving that window don't work, and Ajar says so in one sentence; what you wanted to paste stays
  on the clipboard
- shortcuts with a key still work, but a tapped [[Ctrl]] or [[Alt]] and the [Hyper Key](/docs/reference/hotkeys) don't

**Settings → Permissions** shows this and the state of the camera and microphone.

## Camera and microphone

[Open Camera](/docs/features/camera), the look at yourself before a meeting and [Dictation](/docs/features/dictation) use
them, and only while they are open. Sound is turned into text on your PC and never written to disk. If Windows' own
privacy switch is off, Ajar says so and opens the right page of Windows Settings.

## What you type

Only [snippet keywords](/docs/features/snippets) look at your typing, and only while snippets are on:

- turning them on explains this first
- at most the last 256 characters are held, in memory, and they go when you change apps, use a shortcut or pause for
  15 seconds
- password fields are left out
- importing a backup can never turn snippets on

## What you copy

Items that password managers mark as secret are never kept. You can also leave out whole apps, under
**Settings → Clipboard**.

## What goes online

| Feature | Asks |
| --- | --- |
| Update check | GitHub, twice a day |
| Currencies in the calculator | Coinbase's public rate table, when a sum needs one |
| Weather widget | MET Norway for the forecast, Open-Meteo to find your city |
| AI, MCP servers | The provider you connected |
| Calendars | The servers you added |
| Extensions | Raycast's public store and GitHub, nodejs.org and registry.npmjs.org for the tools they run on, and whatever the extension itself does |
| Dictation models | GitHub, once, when you download one |

The update check is on from the start and has its own switch. Each of the others is off until you use it. Keys, passwords and sign-ins are kept in
the Windows Credential Manager.
