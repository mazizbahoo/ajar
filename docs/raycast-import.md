# Raycast import

Ajar reads the `.rayconfig` file that Raycast 2.0 or later writes with **Export Settings & Data**. Older exports are not read. Choose it in
**Settings → Backup → Import from Raycast**, type the password it was exported with and tick what to bring.

The password is used once, for this file, and forgotten. The file is only read, and nothing leaves this PC.

## What comes

| In Raycast | Here |
| --- | --- |
| Clipboard history | Text, and pictures whose files still exist. Pinned entries stay pinned |
| Snippets | Added to the library, except those already there |
| Quicklinks | Added to the library; `{Query}` becomes `{argument}` |
| Shortcuts | The launcher's, those of matching commands and window actions, and those of apps found on this PC |
| Favorites and aliases | For apps found on this PC |
| Hyper Key, launch at login, tray icon, emoji skin tone, pop to root, compact mode | The same setting |

A Mac's shortcuts change their keys: ⌘ becomes Ctrl, ⌥ becomes Alt, and ⌃⌘ together become Ctrl+Win.

## What does not

A shortcut is brought whole or not at all, because one that lost a key could take over another. The summary counts those with unknown
keys, double taps, apps that are not here, and those whose keys are already in use. Shortcuts set in Raycast's Windows app are counted
there too: their format isn't documented, so they are not guessed.

Extensions, script commands and AI chats are not part of it. Script commands have an importer of their own in **Settings → Commands**.

## The format

```
file = "RAYCFG3\n" ‖ UInt32LE(length of header) ‖ gzip(header JSON) ‖ ciphertext ‖ tag(16)
body = AES-256-GCM(gzip(payload JSON))
key  = scrypt(password, salt, N=16384, r=8, p=1, 32 bytes)
```

`crates/core/src/backup/raycast.rs` reads it. Its tests seal files of their own; never commit a real export.
