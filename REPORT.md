# Report

Ajar 0.1.0, a Windows 11 port of Tinycast `d86200b`. Written on 28 December 2026.

"Windows" below means GitHub's Windows Server 2025 machine: a real desktop, driven with real key presses, but with four
processors, no graphics card, sound, camera or second display. "Tests" are automatic ones on Linux and Windows.

## What works

All eight stages of the plan are built. [PARITY.md](PARITY.md) lists every feature, setting, command and shortcut of the original:

567 rows are done, 47 partial and 18 impossible on Windows, each with its proof or reason.

- **Seen on Windows:** launcher, calculator, clipboard history, emoji, snippets, file search, quicklinks, commands, system
  actions, window management, switcher, menu search, Notes, Settings, backup, Folder Sync, deeplinks, widgets, uninstaller,
  rooms, quick actions, Quick AI and AI Chat with a stand-in model, camera with a test picture, German, the welcome guide.
- **Extensions:** 31 of 35 real ones work, and one more when its server is quick to answer. [docs/extensions.md](docs/extensions.md) names the rest.
- **Dictation** understood recorded speech with all three models. It has never heard a real microphone.
- **AI** was tested against stand-ins for each provider and program, never with a paid account.

## Measured on Windows

| | Goal | Measured |
| --- | --- | --- |
| Palette from the key press to its first picture | 100 ms | 32 ms, at worst 35 |
| One keystroke, from the key to the new list on screen | | 12 ms, at worst 19 |
| Ranking 5,000 entries, one keystroke, on Linux | 16 ms | 2 ms |
| Searching 5,000 clipboard entries, one keystroke, on Linux | 16 ms | 0.2 ms |
| Memory with the palette open, after a long run | 100 MB | 177 to 288 MB |
| Memory after it closed: it never sleeps, as its owner wished | 100 MB | 173 to 288 MB |

**Memory misses the goal.** Most of it is Windows' own web view, which draws the interface. Ajar used to give that up after two
minutes without use, and the next summon then took about a second. Now it stays ready, so that every summon is instant.

## Known gaps

- **The programs aren't signed with a Windows certificate**, so SmartScreen warns before the first start.
- **The dictionary is English only**, and Define Word therefore has no other language.
- **Dictation has three of the four models.** Nobody publishes Qwen 1.7B in a form Windows can run.
- **The calendar's title** is the tray icon's tooltip, as the Windows tray shows no text.
- **Open in Calendar** opens the calendar app, not the one event: no Windows calendar can be told to.
- **Undo in a note** ends when its window closes.
- **The blur is a still picture** of what was behind the window when it opened. Something that moves there, such as a video, doesn't move in it.
- **While a program that runs as administrator is in front**, Windows keeps its keys from Ajar, so the Windows key opens Start there.
- **Not there, with reasons in [DECISIONS.md](DECISIONS.md):** Apple Shortcuts, Flight Tracker, Stage Manager, Secure Input, the icon
  style of macOS, and the window that asks for donations to the original.
- The eight translations other than English were made here. Nobody who speaks them natively has read them.

## To check on a real PC

Nothing here could be tried where it was built.

1. **Blur** and the **Windows key**: the owner saw both work on their PC on 28 December 2026.
2. **Sound**: a real microphone and headset for Dictation, volume and mute, play and pause.
3. **Camera** and joining a real meeting. **Bluetooth** on and off. **Ejecting** a USB stick.
4. **Two displays**, best with different scaling: which one the palette opens on, and moving windows between them.
5. **Lock, sleep and wake**: that shortcuts and the Hyper Key still work afterwards. Restart, shut down and log out.
6. **A Windows in another language**: that apps are found by both names.
7. **Your own accounts**: an AI provider, a calendar server, an extension that signs in.
8. **An update**, once there is a second release: the pill, Relaunch, and the version afterwards.

## Before the first release

1. Bring this branch into `main`. The links in the app, README and website lead there.
2. Make the signing key and save it as the secret `AJAR_SIGNING_KEY`: [docs/releasing.md](docs/releasing.md) has the commands. Keep a copy: with
   another key, installed copies refuse every later update.
3. Under **Settings → Pages**, choose **GitHub Actions** as the source. Then start the workflow **Website** by hand: only that publishes it.
4. Push the tag `v0.1.0`. It is published as a pre-release, with installers and portable archives for x64 and ARM64.
