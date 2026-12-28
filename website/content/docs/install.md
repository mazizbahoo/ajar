---
title: Install
description: The installer, the portable copy, updates and how to remove it all.
---

Ajar runs on **Windows 11**, on ordinary PCs (x64) and on ARM. Every version is on the
[releases page](https://github.com/mazizbahoo/ajar/releases).

## Installer or portable

| File | What it does |
| --- | --- |
| `Ajar-<version>-x64-setup.exe` | Installs for you alone, without administrator rights |
| `Ajar-<version>-x64.zip` | Runs from any folder, and keeps its settings in `data` beside it |

PCs with a Snapdragon or another ARM processor take the files with `arm64` in their name.

**Windows warns before the first start.** Ajar isn't signed with a Windows certificate yet, so SmartScreen shows
"Windows protected your PC". Choose **More info**, then **Run anyway**. To check a download first, compare it with
`SHA256SUMS.txt` on the same page:

```powershell
Get-FileHash .\Ajar-0.1.0-x64-setup.exe
```

## Updates

A released copy looks for a new version twice a day and shows it as a small pill in the launcher. **Update** downloads it,
**Relaunch** starts it. Nothing is installed unless its signature is right. More in [Updates](/docs/reference/updates).

## Remove it

**Settings → Apps → Installed apps → Ajar → Uninstall.** The uninstaller asks whether your data should go too: settings,
notes kept in Ajar's own folder, clipboard history, chats, and the keys and passwords it stored in the Windows Credential
Manager. Without that tick everything stays for the next time.

For the portable copy, turn **Launch at login** off, quit Ajar, and run `ajar.exe --forget-secrets` in its folder. That removes
its keys and passwords from the Credential Manager and its links from Windows. Then delete the folder.

To remove another app and what it leaves behind, use [Uninstall an app](/docs/launcher/uninstall).
