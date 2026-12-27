# Settings file

**Settings → Backup → Sync settings file** keeps the settings, the launcher's items and window management in
`~/.config/ajar/settings.json`. A portable copy keeps the file in its own `data` folder. It is off until you switch it on.

- A change in the app is written to the file a moment later, and an edit to the file applies when it is saved.
- With a file already there, a question asks whether to import it or to replace it.
- A setting the file leaves out keeps its value. One that can't be used is reported and the rest apply.
- Your formatting stays until the app itself has something to write.
- A link to a file elsewhere is followed and kept, so it can live in a repository.

Anything that would let the app read keys, the calendar or the camera has no name in the file; only the app can switch it on. What you
write (notes, snippets, commands, quicklinks) is not in it either.

```json
{
  "general": { "popToRootSeconds": 30 },
  "appearance": { "background": "translucent" }
}
```

Shortcuts are typed as `"ctrl+alt+h"`, and `null` clears one.
