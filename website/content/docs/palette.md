---
title: The palette
description: Move around the floating panel, and make it look and behave the way you like.
---

The launcher, every search screen and Quick AI share one floating panel. AI Chat, Notes, the camera and command output
have windows of their own.

![The palette with its suggestions and apps](/shots/launcher.webp)

## Moving around

| Key | Does |
| --- | --- |
| [[Enter]] | The main action |
| [[Ctrl Enter]] | The second action, often Copy or Show in Explorer |
| [[Ctrl K]] | All actions for the selection |
| [[↑]] [[↓]] | Move the selection |
| [[Tab]] | Launcher → Quick AI → clipboard, and round again |
| [[Esc]] | Clear the search, then go back a screen, then close |
| [[Shift Esc]] | Straight back to the root search |
| [[Backspace]] | In an empty search field, go back a screen |
| [[Ctrl ,]] | Settings |
| [[Ctrl W]] | Close |

[[Ctrl Alt N]], [[Ctrl Alt P]], [[Ctrl Alt F]] and [[Ctrl Alt B]] stand for down, up, right and left. On a keyboard
without Latin letters, shortcuts go by the key's place.

The whole list is under [Keyboard shortcuts](/docs/reference/shortcuts).

## Tab between three screens

From the launcher, [[Tab]] sends what you typed to [Quick AI](/docs/ai) as a question; a hint in the header says when.
From the clipboard, your search moves on to the launcher. Screens whose feature is off are skipped. When the selected row
has fields to fill in, [[Tab]] walks through those first.

## Closing

A screen you opened by its name lies on top of the launcher, so [[Esc]] leads back to your search. One you opened with its
own shortcut stands alone, and the same shortcut closes it.

**Settings → General → Escape Key Behavior** changes what [[Esc]] does with an empty search: go back a screen (the
default), or close at once and start at the launcher next time. **Pop to Root Search** sets how long a closed palette
remembers its screen, from not at all (the default) to 90 seconds.

## Where it opens

**Follow the cursor across displays** is on: the palette opens where the pointer is. With **Drag to move the launcher**
you can put it elsewhere; dotted guides show the usual place, and letting go near it snaps back.

## Look

All under **Settings → General → Appearance**:

| Setting | Choices | At first |
| --- | --- | --- |
| Appearance | System · Light · Dark | System |
| Background | Follow Windows · Translucent · Solid | Follow Windows |
| Show animations | On · Off | On |
| Interface size | Default · Large · Larger | Default |
| Window mode | Compact · Expanded | Compact |

**Background** is the one setting Tinycast doesn't have. Translucent needs Windows' transparency effects; when Windows
refuses, the panel is solid and Settings says why. High contrast themes are respected.

**Compact** opens as a slim bar that grows once you type or press [[↓]]. Up to four buttons beside it are yours to choose
under **Compact Shortcuts**, or turn on **Settings → Widgets → Show Widgets in Compact Mode** to have your
[widgets](/docs/launcher/widgets) there instead.

## Keyboard layout

**Auto-switch input source** uses a layout of your choice while the palette is open and gives yours back afterwards. It is
shown only when Windows has more than one.

## The tray icon

Its menu opens Ajar, the clipboard history and Settings, looks for updates and quits. **Show in system tray** hides it;
your shortcuts go on working, and starting Ajar again always opens the launcher.
