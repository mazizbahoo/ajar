---
title: What works
description: Which extensions were tried, what is supported and what isn't.
---

We install 35 popular extensions from the store into Ajar on Windows, run one command of each, type into it and look at what
appears. **32 of 35 work.** [The list, with the three that weren't shown to work](https://github.com/mazizbahoo/ajar/blob/main/docs/extensions.md),
says what was tried. Nothing that needs an account was.

## Supported

- **Screens:** `List`, `Grid`, `Detail`, `Form` and `ActionPanel`, with everything in them
- **API:** clipboard, storage, cache, preferences, toasts, alerts, navigation, files, apps, selected text, starting other
  commands and signing in with OAuth
- **Commands:** with a screen, without one, refreshing in the background, and in the system tray
- **Node:** all of it, since each command runs in a real Node process

## Not supported

| What | Why |
| --- | --- |
| Extensions that need macOS, for example AppleScript | Windows has nothing for them. Ajar names what is missing |
| `AI`, `BrowserExtension`, `WindowManagement` | They are Raycast's own services. Using one says so |
| Swift and Rust parts, when built from GitHub | They need their own tools. The store's builds bring theirs |
| AI tools (`tools/`) | Not shown |
