# Backup

**Settings → Backup** saves the ticked parts as one `.ajar` file and brings them back, here or on another PC. The launcher's
**Export Backup** saves everything, and **Import Backup** brings in all that a file has.

A `.ajar` file is an ordinary zip and is **not encrypted**. It can hold your clipboard history and notes, so keep it where you would keep those.

| Part | In the zip | On import |
| --- | --- | --- |
| Settings & Shortcuts | `settings.json` | Replaces |
| Clipboard History | `clipboard/` | Adds what is missing |
| Snippets | `snippets/*.md` | Adds what is missing |
| Notes | `notes/*.md` | Added beside yours |
| Quicklinks | `quicklinks.json` | Replaces |
| Custom Commands | `custom-commands.json` | Replaces, after a question |
| Window Management | `window-management.json` | Replaces |
| Launcher Learning | `learning/` | Replaces |

A shortcut that is already in use here stays with its owner, and the summary says so. Features that watch keys or index files are not
switched on by an import; the summary offers them instead.

Passwords, API keys, MCP servers, chats, Quick Actions and dictation models are never included.
