# Keyboard shortcuts

Every chord of the original and the keys Ajar uses for it. ⌘ becomes Ctrl and ⌥ becomes Alt. Where a chord with ⌃
would then clash, it becomes Ctrl Alt. The table in code is `windows_keys` in `crates/core/src/palette.rs`, where a
test makes sure no two actions share a chord.

The palette opens with a tap on the Windows key, where the original has ⌥ Space. The Start menu stays shut while the key is
Ajar's, and Win with another key is still Windows' own. Another shortcut can be recorded in Settings.

| Original | Ajar | Action |
|---|---|---|
| ⌘⌫ | Ctrl ⌫ / Ctrl Delete | the screen's own delete |
| ⌃X | Ctrl Alt X | Delete the selected item (Ctrl X stays Cut) |
| ⌃⇧X | Ctrl Alt Shift X | Delete all items |
| ⇧⌘C | Ctrl Shift C | Copy file |
| ⌥⌘C | Ctrl Alt C | Copy name |
| ⌃⌘C | Ctrl Alt Shift C | Copy path (⌃⌘ and ⌘ would both be Ctrl) |
| ⇧⌘T | Ctrl Shift T | Copy text |
| ⇧⌘↵ | Ctrl Shift Enter | Copy calculation |
| ⇧⌘V | Ctrl Shift V | Paste file |
| ⌘Y | Ctrl Y | Quick look |
| ⌘O | Ctrl O | Open in app |
| ⌘I | Ctrl I | Show details |
| ⇧⌘F | Ctrl Shift F | Add to or remove from Favorites |
| ⇧⌘H | Ctrl Shift H | Hide from Search |
| ⌃⇧Q | Ctrl Shift Q | Quit application |
| ⌃⌥⇧Q | Ctrl Alt Shift Q | Force quit application |
| ⌃⇧M | Ctrl Shift M | Minimize window |
| ⌃⇧H | Ctrl Alt H | Hide application (Ctrl Shift H is Hide from Search) |
| ⌘R | Ctrl R | Restart |
| ⌘N | Ctrl N | New item |
| ⌘E | Ctrl E | Edit |
| ⌘D | Ctrl D | Duplicate |
| ⌘F | Ctrl F | Show in Explorer |
| ⌥⌘, | Ctrl Alt , | The screen's settings |
| ⌘J | Ctrl J | Continue in AI Chat |
| ⌘. | Ctrl . | Pin |
| ⌘0, ⌘+, ⌘- | Ctrl 0, Ctrl +, Ctrl - | Emoji: actual size, larger, smaller |
| ⌥⌘↑, ⌥⌘↓ (pinned emoji) | Ctrl Alt ↑, Ctrl Alt ↓ | Move a pinned emoji |
| ⌘1…⌘0 | Ctrl 1…Ctrl 0 | Open a favorite; hold Ctrl to see the digits |
| ⌘K | Ctrl K | Actions |
| ⌘P | Ctrl P | The header's filter |
| ⌘, | Ctrl , | Settings |
| ⌘↵ | Ctrl Enter | Secondary action |
| ⌥↵ | Alt Enter | Paste and keep the palette open |
| ⌥⌘↑ / ⌥⌘↓ | Ctrl Alt ↑ / Ctrl Alt ↓ | Move a favorite |
| ⌘ Esc | Shift Esc | Go to root search (Windows keeps Ctrl Esc for the Start menu) |
| ⌃N / ⌃P / ⌃F / ⌃B | Ctrl Alt N / P / F / B | The same as ↓ / ↑ / → / ← |
| ⌫ in an empty search | ⌫ | Go back a screen |
| ⌘W | Ctrl W | Close the palette |
| ⌥⇥ (snippet editor) | Ctrl Tab | Type a tab (Alt Tab switches windows) |

## Argument fields in the header

Tab and Shift Tab walk the fields and the search field, and so do → and ← at a field's edge. Space opens a field with
choices, Enter runs the row or moves to the first required field still empty, and Escape, ↑ and ↓ go back to the search field.

## Window shortcut presets

Nothing is bound until a preset is chosen or a shortcut is recorded.

| Original | Ajar | Preset and command |
|---|---|---|
| ⌃⌥ with a key | Ctrl Alt with the same key | Rectangle: halves, quarters, thirds, sizes |
| ⌃⌥⌘ ← / → | Ctrl Alt Win ← / → | Rectangle: previous and next display |
| ⌥⌘ with a key | Ctrl Alt with the same key | Spectacle: halves, center, maximize |
| ⌃⌘ ← / → and ⌃⇧⌘ ← / → | Alt Win ← / → and Alt Shift Win ← / → | Spectacle: corners (Ctrl Win and an arrow switches desktops) |
| ⇥ / ⇧⇥ in Switch Room | Tab / Shift Tab | Next or previous layout that fits |

## Uninstall Application

| Original | Ajar | Action |
|---|---|---|
| ↵ | Enter | Uninstall Application |
| ⌘↵ | Ctrl Enter | Select or unselect the file |
| ⌥⌘C | Ctrl Alt C | Copy Path |
| ⇧⌘O | Ctrl Shift O | Show in Explorer |
| ⇧⌘I | Ctrl Shift I | Show Properties |

## Notes

| Original | Ajar | Action |
|---|---|---|
| ⌘N / ⌘P / ⌘O | Ctrl N / Ctrl P / Ctrl O | Create a note, open the switcher, open the notes folder |
| ⌘W / Esc | Ctrl W / Esc | Hide the window (Esc closes a menu, find or the switcher first) |
| ⌘⌫ in the switcher | Ctrl Backspace | Move the selected note to the Recycle Bin |
| ⌘F | Ctrl F | Find in the note |
| ⌘Z / ⇧⌘Z | Ctrl Z / Ctrl Y or Ctrl Shift Z | Undo, redo |
| ⌘B, ⌘I, ⌘E, ⌘K | Ctrl B, Ctrl I, Ctrl E, Ctrl K | Bold, italic, inline code, link |
| ⇧⌘X, ⇧⌘B | Ctrl Shift X, Ctrl Shift B | Strikethrough, quote |
| ⇧⌘7 / 8 / 9 | Ctrl Shift 7 / 8 / 9 | Numbered, bullet and task list |
| ⌥⌘1 / 2 / 3 / 0 | Ctrl Alt 1 / 2 / 3 / 0 | Headings, plain text |
| ⌥⌘C, formatting bar | Ctrl Alt C, Ctrl Alt T | Code block, show or hide the formatting bar |

## Meetings and the camera

| Original | Ajar | Action |
|---|---|---|
| ↵ | Enter | Join the meeting, or open the calendar where it has no link |
| ⌘↵ | Ctrl Enter | Copy the meeting's link; in the form, create the event |
| ⌘O / ⌘I | Ctrl O / Ctrl I | Open in Calendar, show the details |
| ↵ / Esc in the camera | Enter / Esc | Take the photo or join, close |

## Widgets

| Original | Ajar | Action |
|---|---|---|
| ← / → | ← / → | Previous or next widget |
| ↓ | ↓ | Back to the first result |
| ⇧⌘↑ / ⇧⌘↓ | Ctrl Shift ↑ / Ctrl Shift ↓ | Previous or next page of the selected widget |
| ⌘+ / ⌘− | Ctrl + / Ctrl - | Widen or narrow a widget in a row of two or three |

## Quick AI and the Quick Action panel

| Original | Ajar | Action |
|---|---|---|
| ↵ | Enter | Send, or stop a reply that is coming in |
| ⌘V | Ctrl V | Attach a picture, PDF or text file |
| ⌫ in an empty message | ⌫ | Remove the last attachment |
| ↵ / ⌘C / Esc in the panel | Enter / Ctrl C / Esc | Replace the selection, copy the result, close |
