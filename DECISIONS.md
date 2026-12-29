# Decisions

Two lines each: what was chosen, and why.

**Accent.** The jar's purple from `brand.json` stands wherever the original shows blue, and the Windows accent is never used.
The owner chose it after seeing the blue one on a PC. Text in it is a lighter shade on dark ground, for contrast.

**One crate for app logic.** `crates/app` holds the state machine shared by the Tauri shell and a Linux dev server.
It lets the real UI run in Chrome against a fake platform, so screens can be compared without Windows.

**Preferences.** One JSON map with the original's raw keys, instead of the Windows registry.
It mirrors user defaults, keeps `settings.json` and backups compatible, and makes a portable build possible.

**Menus.** The actions menu and pop-ups are drawn inside the palette's webview, not in windows of their own.
Every extra WebView2 window costs memory and tens of milliseconds, and the menus always sit inside the panel.

**Support reminders.** The original's donation prompts and links are left out.
The brief forbids copying donation links, so a reminder would have nothing to point to.

**Placement maths.** Written with y growing downward; the original's test displays are mirrored in the tests.
Windows measures from the top left, and flipping at one boundary would only invite sign errors.

**Unset or mistyped preference.** Reads as its default instead of failing.
This is what the original gets from `UserDefaults`.

**Exchange rates.** Fetched from Coinbase's public rate table, which covers money and crypto, only when a sum needs one.
The original asks its author's own server, which isn't ours to use; Coinbase needs no key and gets nothing but the request.

**Dates and zones.** `jiff` with its bundled time zones, and `icu_calendar`; names and clock patterns are passed in.
The engine stays pure and gives the same answer in a test on any machine.

**Interface text.** The English sentence is the lookup key, as in the original's string catalogue.
Its translations can then be carried over without inventing ids.

**Overlay windows.** The readout and the dialog get a window when there is something to show.
An idle app keeps one hidden WebView2 page instead of three.

**Clear glass.** On Windows the panel puts a thin material tint between the acrylic and the 40% scrim.
Raw acrylic is greyer than macOS glass, and white text lost contrast over bright windows.

**Minimise-to-root key.** The original's ⌘Esc became Shift+Esc.
Ctrl+Esc opens the Start menu and Windows never passes it on.

**Enter in dialogs.** Enter presses the default button, or the button reached with Tab.
macOS uses Space for the second case, but Windows users expect Enter to press what is focused.

**Test driver.** The `drive` feature opens a debugging port so CI can drive the real window. Releases are built without it.
Nothing else lets a script look inside WebView2 while it sends real key presses.

**Clipboard capture.** Windows tells the app about each change, so nothing polls. The original has to poll on macOS.
Items marked by password managers, or excluded from Windows' own history, are ignored like the original's concealed types.

**Pictures on the clipboard.** Written as PNG and DIB, without the file reference the original adds.
Many Windows apps would paste the file instead of the picture.

**Text in PDFs.** Pages are drawn and read with Windows OCR, because Windows has no way to ask a PDF for its text.
It reads fewer unusual fonts than the original's PDFKit, and nothing else is needed to ship.

**Paste into elevated windows.** Windows drops keys sent to an app that runs as administrator.
The item stays on the clipboard and a message says so in one sentence.

**Formatting.** `rustfmt.toml` holds the width the code is written in. `cargo fmt` is not run over untouched files.
Its output still differs in places, and mass reformatting hides real changes.

**Emoji pictures.** Glyphs come from Segoe UI Emoji, as Apple's drawings may not be shipped. Windows has no country
flags, so a small Twemoji font draws those in the picker; other Windows apps still show two letters.

**Apple logo in the symbol list.** Left out: only Apple's fonts have a picture for that character.

**File index.** A helper lists the disk: `ajar.exe` itself with `--index`, at low priority, so its memory goes when it
ends. Each index has its own file name, because Windows won't replace a file that is still mapped.

**Changes made while the app was closed.** Windows keeps no such history for ordinary programs. The stored index
answers at once, and a new one is made quietly ten seconds after the start.

**What is not indexed.** The defaults follow the original's idea with Windows names: AppData, `$Recycle.Bin`, and so on.
Hidden means a dot in front or the hidden attribute. App bundles and Full Disk Access don't exist here.

**Move to Recycle Bin.** Nothing is asked first, like the original, because it can be undone.
Where Windows would delete for good instead, the app refuses and says so.

**Quick Look.** Windows has none, so the app draws pictures, PDF pages, text, sound and film in a window of its own.
Other file types don't offer it. Ctrl Y opens it, so redo in the search field is Ctrl Shift Z.

**Share.** Opens Windows' own share window, the closest thing to the original's share menu.

**Hearing keywords.** One low-level keyboard hook, only while snippets are on; it hands keys to another thread and keeps none.
Password fields are asked for through UI Automation, and no answer counts as a password field.

**Putting a snippet in place.** Short text is typed; longer text is pasted over a borrowed clipboard that is given back.
Windows has no way to replace text like the Mac's accessibility write, so the original's second method is the only one here.

**The placeholder menu.** The original's menu may hang out of the palette; ours stays inside it.
It opens above its button where there is no room below.

**Snippets in a password field or an administrator's window.** Nothing is typed there; asked for by hand, the app says so.
A typed keyword simply stays as it was typed.

**One copy written in several steps.** The clipboard is read 60 ms after its last change, not at every step.
Reading in between stopped other apps from finishing their copy.

**Windows paths with forward slashes.** `C:/Users/x` counts as a path in a quicklink, where the original takes it for nothing.
On Windows both spellings are common, and reading it as a web address would help no one.

**A new window for a quicklink.** `--new-window` goes to the app a web address opens with, and only for web addresses.
Without a chosen app it goes to the default browser itself, for Windows passes no arguments along with an address.

**The edge of a focused argument field.** It is purple like everything else that is chosen or focused, where the original takes the Mac's accent.

**The shell for custom commands.** Windows PowerShell, which every PC has, without the profile unless "Load shell environment" is on.
The text and the values travel in environment variables and never become code; `AJAR=1` stands where the original sets its own.

**Words in the command editor.** The hint speaks of the PowerShell profile, and the example is `shutdown /l`.
The original names zsh files and a `pmset` command that Windows doesn't have.

**Commands that begin with `#!`.** The named program runs them from a temporary file, found by its name in PATH.
WSL's `bash` is passed over, for it sees another file system; with none found the run ends with 127, as on a Mac.

**Importing Raycast scripts.** Each becomes a call of the script by its path, and a `.ps1` needs no `#!` line.
`.bat` and `.cmd` files are left out, because cmd would read values as code.

**Showing output.** The run gets a real console behind the scenes, so programs print colours and progress as in a terminal.
Stop sends Ctrl C, and two seconds later ends whatever the command started.

**The output window.** An ordinary Windows window with its title bar in the page's colour.
It keeps the last 256 KiB, and Copy leaves the colours out.

**Hiding apps.** "Hide All Apps Except Frontmost" minimizes the others, for Windows has no hidden apps.
An app counts as hidden when all its windows are minimized, and "Unhide" brings those back without taking the focus.

**Stage Manager.** The action is left out, because Windows has nothing like it.
Snap layouts and virtual desktops do other things and would surprise whoever chose it.

**Emptying the Recycle Bin.** Ajar always asks first and Windows then doesn't ask again.
The original reads Finder's own warning switch, which Windows only has per drive.

**Restart, Shut Down and Log Out.** They never force an app to close, so one with unsaved work can still ask.
Shutting down keeps Windows' fast start-up, as the Start menu does.

**Sleep on newer laptops.** Those with Modern Standby have no other sleep, so the action turns the display off and they doze by themselves.
A PC that supports neither says so.

**Showing the screen saver.** Windows ships with none chosen, so the action then says that and opens the page to choose one.
Failing silently would look like a fault.

**Ejecting disks.** USB drives are removed as "Safely Remove Hardware" does; discs and cards are dismounted and ejected.
The system's disk, internal disks and network drives are never touched.

**Quit All Applications.** File Explorer stays open, as Finder does in the original, and so does Ajar.
Each app is asked to close and never ended by force.

**Percentages.** Volume follows the way Windows' regional format writes a percentage.
The original takes the same from the Mac's region.

**Search scopes.** The first one is the Start menu's own list, which also holds the Microsoft Store's apps; folders and single programs can follow.
In a folder, `.exe` files and shortcuts take the place of app bundles, one subfolder deep and the newest version first, as in the original.

**Several copies of one app.** Windows gives apps no shared identifier, so each copy counts as an app of its own.
Copies with one name tell their version or folder apart, as the original does.

**Dragging an app out.** The row carries the app's entry in the Start menu, so Windows makes a shortcut where it lands.
Handing over the program's file would copy it away from the files it needs.

**Global shortcuts.** Windows holds the ones with a key, and refuses a key another program has; the recorder and a message then say so.
The original only learns that from macOS while onboarding, but on Windows the shortcut would simply never work.

**Win, Alt and Ctrl on their own.** Each side's key can be a shortcut, tapped once or twice, as on a Mac; the Globe key has no counterpart.
A bound tap keeps the Start menu or the menu bar shut, and the first half of a double tap still opens it.

**Shortcuts while an administrator's window is in front.** Those with a key work; tapped modifiers do not, for Windows hides such keys from us.
The original has the same gap under Secure Input, whose workarounds have no place on Windows.

**Opening an app that already runs.** Its last window comes forward, as on a Mac, instead of a second copy starting.
An app's own shortcut minimizes it when it is in front, for Windows has no hidden apps.

**Fullscreen for any window.** Windows has none, so ours takes the frame off and covers the display, and puts everything back after, also when we quit.
An app showing its own fullscreen (F11, a film) is left alone with a sentence, for only the app knows the way out.

**A command that fills the whole display maximizes for real.** The corners, the maximize button and dragging the window down then work as usual.
With a gap it is an ordinary window of that size, as in the original.

**Switching desktops.** By sending Ctrl Win and an arrow, Windows' own documented shortcut, so Windows' slide is seen and nothing wraps around.
The rows say Desktop, which is the word on Windows; “Space” still finds them.

**Windows that can't be moved.** One sentence says why, where the original does nothing without a word.
Commands that merely lead nowhere, such as the next of one display, stay silent as there.

**Shortcut presets.** ⌃⌥ and ⌥⌘ are Ctrl Alt, and ⌃⌥⌘ is Ctrl Alt Win. Spectacle's ⌃⌘ corners are Alt Win and Alt Shift Win.
Ctrl Win and an arrow belong to Windows' desktops, so those could never be registered.

**Displays in a layout.** The original knows a display by the id macOS gives it. Ours goes by the monitor's device path,
which stays the same over restarts; the same monitor in another socket counts as another display.

**Putting a room's other windows away.** The original hides whole apps and parks spare windows in a corner of the screen.
Windows can do neither to another app's windows, so they are minimized, and those rooms put away come back when it ends.

**Windows on other desktops.** For a room they count as not open: Windows offers no documented way to bring one over.
Entering then opens nothing new for that app and names it as not open.

**The room preview.** One window that spans every display, where the original has one for each.
Cards can glide between displays, and only one page has to be kept.

**Reading an app's menus.** Classic menus are read from Windows, others through UI Automation, and none is opened for it.
An app that fills its menus only as they open, such as the new Notepad, lists the menus themselves, and ↵ opens one.

**The Apple menu.** Its place is taken by the window's own menu, with Move, Size and Close, which is also the same under
every app. It is off by default as there.

**Leaving the window list up to date.** The original is told when an app ends. Ours looks twice a second, and only while the list is open.

**The Hyper Key.** Windows lets a hook swallow Caps Lock itself, so nothing is remapped and nothing has to be put back.
In its place Ctrl, Alt, Win and Shift go down for real, with a key that means nothing after them, so Start and Office stay shut.

**Secure Input Compatibility.** There is no Secure Input on Windows, so the setting has no meaning and is not shown. While a
window that runs as administrator is in front, Windows keeps its keys from us, and the Hyper Key is an ordinary key there.

**How an app is uninstalled.** The original moves the app itself to the Trash. On Windows an installed app has an uninstaller,
so that runs first and the question says it is final; its leftovers, and apps that were only copied there, go to the Recycle Bin.

**Where leftovers are looked for.** Roaming, Local, LocalLow and ProgramData, a maker's own folder in them, and shortcuts that lead
to the app. A name must match in full, and the user's own folder is never searched, as there.

**Chords in the uninstall menu.** The original prints ⌥⌘C, ⇧⌘O and ⇧⌘I there without answering to them. Ours work:
Ctrl Alt C, Ctrl Shift O and Ctrl Shift I. Get Info is the Properties window.

**Drop guides.** Three thin native windows draw the dotted lines, so a drag needs no further web page. Windows has no haptics,
so the ticks of the original are left out; the flash says the same.

**Chords on a keyboard without Latin letters.** They go by the key's place, as the original reads them from its Latin layout.

**Apps by their English name.** On a Windows in another language the Start menu's shortcut files and a package's own name
still carry the English one, so typing it finds the app, as the original does with an app's other languages.

**What an uninstall waits for.** An app that goes to the Recycle Bin must have no process left, tray or not. One with an
uninstaller only closes its windows, since its uninstaller knows how to end the rest.

**An entry that only shares the app's name.** It is not used when its folder, icon or uninstaller stands elsewhere, because that is
another copy. An app that is part of a larger product says so before that product's uninstaller runs.

**A command to uninstall without quotes.** The longest beginning that is a file runs, and none is refused. Windows' own guess at
the first space could start another program.

**Fullscreen on the window itself.** What a window was like before is kept in its window properties, so the next start gives it its
frame back even after a crash.

**Copies that arrive late.** When an app takes longer than a second to copy a selection, the copy counts as the user's own, as in
the original.

**Settings pages as data.** The core describes each page as groups of lines and one generic page draws them, so what a control does
stays in the core and every page looks the same.

**Input source while the launcher is open.** Windows has no call to set another window's layout, so the window with the keyboard is
asked to change it. With only one layout installed the setting is not shown, as there is nothing to choose.

**Launch at login.** The user's `Run` list, read again whenever Settings comes to the front, because the Task Manager can switch it
off too. The original asks macOS the same way.

**Editors inside the Settings window.** The original opens a panel of its own over Settings; here it is drawn over the page, dimmed the
same way, and shrinks with the window, so it can never lose its buttons off the screen.

**Hyper Key diagnostics.** Windows keeps no list of who listens to the keyboard, so "Apps Changing Keys" is left out. Known remappers
that run are named, and the `Scancode Map` and PowerToys' own list are read for the key itself. Secure Input and Karabiner are macOS's.

**Permissions.** Windows asks for no permission to paste or move windows; the only limit is apps that run as administrator, so that is
what App Control tells. Calendars and Full Disk Access have no equivalent. Running as administrator is not offered.

**Onboarding.** The page that grants Accessibility is gone: Windows needs no permission to paste. The Windows key is set from the start, so the
last step tries it instead of offering it; Spotlight's notices have no equivalent.

**Onboarding's opening.** The original dims the display and zooms through its mark for three seconds. Ours opens at once, as the original
does with animations off, until that piece is built.

**The note's window.** It stays open beside other work, so Windows draws its corners (8 px) and shadow and resizes it at its edges:
a margin for the original's larger shadow would swallow clicks beside it.

**Menus over a note.** The switcher and the heading menu are drawn inside the note's window, which grows for them and shrinks back,
where the original opens popovers of their own.

**Undo in a note.** The history lasts while the window is open, because its web view is destroyed when it closes. The text is always saved.

**Titles of notes.** Characters Windows forbids in file names are replaced, and a removed note goes to the Recycle Bin.

**Note shortcuts.** The keys with ⌘⌥ keep their letter or digit with Ctrl Alt, and AltGr never triggers them, so it still types its own characters.

**Finding a city for the weather.** Apple Maps is replaced by Open-Meteo's place search (GeoNames), asked only while someone types in
Settings › Widgets. It sees the letters typed and the language, nothing else.

**Weather requests.** The forecast comes from MET Norway as in the original, with the place rounded to about a hundred metres. The request
names the app and its version and no address to write to; MET Norway recommends adding one, which is left to the maintainer.

**Flight Tracker.** Hidden: its flights come from a server run for the original alone. An imported layout keeps the card's place unseen.

**Now Playing.** Windows' own media controls answer for whatever plays, so there is no choice of player and no permission to ask for.
With nothing playing the card opens Windows' media player, and a player that can't be paused from outside is opened instead.

**Graphs.** They open the Task Manager in place of Activity Monitor. Temperatures follow the country set in Windows.

**Agenda, AI usage and chat cards.** They join the gallery with the calendar and AI pages they depend on.

**Adding a clock.** One menu with a search field and a heading per region, where the original opens a menu inside a menu.

**Who opens our links.** The app writes `ajar://` into the user's own list in the registry each time it starts from a new place, because a
portable copy has no installer to do it. The installer takes it out again.

**Names of notes in a link.** A backslash is refused as well as a slash, since both separate folders on Windows.

**Karabiner-Elements.** Its example is one for AutoHotkey here.

**Backup files.** One zip with a manifest, format 1, ending in `.ajar`. The original's own backups are not read: their settings, apps and
shortcuts are a Mac's.

**After an import.** Everything applies at once, so the original's request to quit and reopen is left out. Shortcuts of snippets stay
behind, because they belong to file names that change on the way in.

**Raycast shortcuts.** A Mac's ⌘ becomes Ctrl, and ⌃⌘ together become Ctrl+Win. Shortcuts written by Raycast's Windows app are counted as
unsupported, since their format is not documented and a guess could take someone else's keys.

**Quit Raycast.** Windows' Restart Manager asks it to end, as it does before a shutdown, because it lives in the tray with no window to close.

**settings.json.** It is `~/.config/ajar/settings.json`, as the original's; a portable copy keeps it beside its data. The background setting is
`appearance.background`, and keys of features we don't have are left out.

**Alt+Space in a recorder.** Windows keeps this chord for a window's own menu and the page never hears it, so the window passes it on.

**Opening animation.** Purple light, and the jar from `brand/`, which rises, opens and lands as the guide's logo. The guide has no
accessibility step, as Windows needs no such permission.

**Dropping an export on the guide.** Files dropped on the window are read by the shell, never by the page, which has no file access.

**Languages.** The original's catalogue is reused where a text is the same; texts about Windows are translated by us, not by native speakers.
The first start takes the first language of Windows if we ship it, else English; a change waits for a relaunch, as in the original.

**Folder sync instead of iCloud.** A folder that OneDrive, Dropbox or a share carries takes CloudKit's place, one file per item, merged by the
original's rules. The items are not encrypted, which the page says; passwords, API keys and custom commands never go there.

**Sync pages.** The Mac's "Setup on a new Mac" and the list of computers are kept, worded for PCs. Kinds that need AI or dictation stay
hidden until those are built.

**Icon style.** macOS restyles icons by a system setting that Windows does not have, so the choice is left out. settings.json still accepts the key.

**Support window.** The original's asks for money for its author. We neither copy its links nor collect any, so window, command and reminders are hidden.

**Menus.** The original gives each menu a window of its own, for its blur. Ours are drawn in the palette's window, which is large enough for the longest.

**Two notes that collide in folder sync.** When a sync tool keeps both of two notes saved at once, the later one keeps the name and the other
goes on as "… (Conflict)". CloudKit never leaves two copies behind, so the original has no rule for it.

**Two quicklinks of one name.** Made on two PCs at once, the one with the lower id stays on both. Otherwise each PC could drop the other's.

**Limits for backups.** An archive may unpack to 200 times its size plus 256 MB, at most 20 GB, so a crafted one can't fill the disk.

**Extensions run in Node.** One process per running command, in the user's own Node 22 or newer, else ours from nodejs.org, whose checksum is
fixed in the source. The original's runtime is private, so ours is written from its docs, the public `@raycast/api` types and real extensions.

**esbuild for GitHub builds.** Fetched once from the npm registry with a fixed checksum. Packages install without their install scripts, and only
the build is kept.

**Swift and Rust parts.** An extension built from source leaves them out and says so once one is used; the store's builds bring their own programs.

**Extension toasts.** Drawn as our pill with the first action only, for there is no room for more. Its shortcuts still work.

**Menu bar commands.** They stand in the notification area, where Windows shows no text beside an icon, so the title goes into the tooltip.

**Signing in.** Before an extension opens the browser the app asks once, naming the service. Nothing
opens a page that the user did not ask for.

**One extension starting another.** It is asked for the first time and can be remembered, like a
command run from a link.

**Extension icons.** Raycast's own drawings are not ours to ship, so its 444 names map to Phosphor's nearest, 13 tints instead of 18.

**Raycast import on Windows.** Both of Raycast's folders are read. When both hold one extension, the one changed last wins.

**Date fields in extension forms.** Drawn by the system's own date control, which knows the user's calendar and format.

**Widgets from extensions.** The original has them in its development builds only, so they are hidden here too.

**Programs an extension starts.** They outlive the command, as on a Mac, so that an app it opened stays. Only its own Node process is ended.

**An extension under another one's name.** A build from GitHub or a folder never replaces one that came from elsewhere, whose passwords it would inherit. It asks to uninstall that one first.

**The on-device model.** Apple Intelligence becomes "Local Model": an Ollama or OpenAI-compatible server on this PC, `localhost:11434` unless
changed on its Advanced page. Only a loopback address is taken, and an unreachable server is said, never replaced by another provider.

**Secrets for tools Codex starts.** `ajar.exe --mcp-relay` hands them over by environment, so a key never stands on a command line.

**Credentials on Windows.** Where the original says Keychain, keys, headers and tokens go to Windows Credential Manager, never to settings or backups.

**Plan usage opens a panel of our own, not a native menu.** A Windows menu can't hold meters or two lines in a row. The panel is one window that hangs from the icon, and the calendar will use the same.
"Menu bar" reads "system tray" everywhere, and the original's submenu opens in place. After sleep the next reading comes within three minutes, for we ask Windows for no wake event.

**Mathematics becomes MathML with `temml`, in the interface.** The browser part of Windows draws MathML itself, so no fonts or styles of a formula library are shipped.
Markdown, code colours and find work in the interface too, where the text is shown; the core sends plain text.

**Chats also take `ps1`, `bat` and `cmd` files as text.** They are to Windows what shell scripts are to the original.
HEIC pictures are refused with the usual sentence, for Windows has no decoder for them unless the user installs one.

**An MCP stream over HTTP is left once its answer came.** The original keeps it open for messages nothing uses.
The count of a server's tools is told in singular and plural, which the original leaves out.

**Translate asks the Quick Actions model, in 46 languages.** Windows has no translator that apps can use, so there is nothing to download first and no page for it.
It keeps the original's limits: no instructions and no model of its own.

**Quick Actions need no permission on Windows, so turning them on asks once in a dialog of ours.** An app that runs as administrator is told as the reason when its text can't be read.
Dismissing the panel also stops a reply that is still coming, for nothing could show it any more.

**The language in the panel's title is the browser's own list.** The panel ends where its text does, and only that list reaches past the window.

**A Quick Action on one of our notes goes through the note's own window.** UI Automation would read our page like any other app's, but undo and the note's caret stay right this way.

**Define Word brings its own English dictionary: WordNet 3.1, with sounds from CMUdict.** Windows has no dictionary that apps can read, and asking a website would send every keystroke away.
Six megabytes, part of the program and read block by block. The reader of Apple's dictionary pages has nothing to read here, so it is not ported.

**"Open in Dictionary" is "Open in Wiktionary".** It is the fuller dictionary for other words and languages, in the interface's language, and opens in the browser only when asked to.

**The author of Tinycast is named in NOTICE.md and in one line of the README.** The owner of Ajar asked for that; everything else, the app and the website included, says "based on Tinycast" and leads there.
Every other copyright line is Ajar's own, from `brand.json`. The installer and the portable zip carry that same NOTICE.md and LICENSE, as the AGPL asks of every copy.

**The first release is v0.1.0, marked as a beta.** On GitHub it is the latest release and not a pre-release, for the repository's page shows only that one.
Later betas are the same. Only a version with a suffix is a pre-release.

**Calendars are CalDAV accounts, subscribed iCal addresses and `.ics` files.** Windows gives a classic app no calendar store to read. Passwords and secret addresses stay in Credential Manager.
Opening the palette reads them again only if the last read is a minute old, since each read asks a server and not a local store.

**The next meeting's title is the tray icon's tooltip.** The Windows tray has no room for words. "Open in Calendar" opens the calendar app itself, for none can be told to show one event.

**The camera's window holds the camera itself.** WebView2 opens it for that window and no other, and the picture never leaves the page but for a photo that goes to the clipboard.
A click on the taskbar, or on what opens from it, keeps it open, as the menu bar and the Dock do for the original.

**The palette's page never goes.** The original drops it after ten minutes. The owner wants every summon to be instant, and gives the memory for it.

**Dictation runs on sherpa-onnx, in a program of its own, `ajar-dictation.exe`.** Core ML is Apple's. The models come from that project's GitHub releases, checked, and only when asked for.
Redux is NVIDIA's small FastConformer (10 languages), Ultra is Parakeet TDT 0.6B v3 (25), Qwen is Qwen3-ASR 0.6B. The larger Qwen is not published in this form, so it is left out.

**Enter and Esc end a dictation as global shortcuts, held only while it records.** The panel never takes the focus, so the app that gets the text keeps its caret.
Windows tells when a shortcut goes down but not up, so holding to talk looks at the keys until they are up.

**The two sounds of Dictation are our own, made from tones when the app needs them.** The original's come with macOS.

**Power Automate has no section of its own.** It tells other apps neither which flows there are nor when one is gone, and reading its private files would break with any update, so the page is not offered.
A flow still runs from the launcher and by a global shortcut: its `ms-powerautomate:` run link is made a quicklink.

**One app id for every channel.** The channel is built in by the release workflow (`beta` below 1.0), and any other build never looks for updates.
A beta also takes finished releases, so nobody is left behind on the last beta.

**Updates come as the portable archive, signed, for installed and portable copies alike.** The files are swapped when the app closes; the original uses Sparkle, which is for the Mac.
The Ed25519 signature covers the archive's name and its SHA-256, so an old release can't pass for a new one.

**An MCP server that arrives by sync, or whose address or program changed there, is off until it is allowed on this PC.** Its credentials here are forgotten then.
The folder can be shared, and a changed file must not start a program or receive a token.

**The installer is Tauri's NSIS one, for one user and without administrator rights.** It asks when removing whether the data goes too, and then settings, cache and stored secrets all go.
The cache has the app id as its folder, so it never mixes with the program.

**`THIRD-PARTY.txt` is made for every release instead of kept in git.** It would be out of date with the next library; the script stops the build at a licence that isn't known to fit.

**Website.** A Next.js export for GitHub Pages in `website/`, with a hero shaped like a lid that stands ajar over the live palette.
Tinycast's page has a centred headline over a picture. Its author is credited in `NOTICE.md` only, so the site links there.

**Pictures on the website.** They are taken from our own interface in Chrome over a plain gradient (`scripts/site/shots.mjs`).
Pictures from Windows show the test machine's desktop, which has no graphics card and draws no blur unless forced.

**An update is also put in place when Windows shuts down or the user signs out.** Its files are swapped one by one, the program last, and `.ajar-files` lists them for the uninstaller.
A swap that breaks off half way leaves the old program, which tries again.

**A portable copy keeps its secrets under names of its own** in the Windows Credential Manager, so that removing the installed one leaves them alone.
Both used the same names before.

**Workflows that run what others wrote can only read the repository.** A second job, which runs nothing but git, keeps the results.
Pictures over a real wallpaper need the blur forced on, since GitHub's machine has no graphics card.

**The key hook is renewed when another window comes forward, and watched while the Hyper Key is held.** Windows silently drops a hook that took too long, and passes it by in a program that reads raw input, which Tauri does unless told not to.
The original is told by macOS when its event tap was cut off; Windows says nothing.

**The Windows key opens the launcher.** A tap on it alone, let go without another key. Start stays shut because Windows is shown a key without a meaning in between.
That key is sent when the Windows key goes up: sent when it goes down, it reaches Windows first and Start opens too.
The owner asked for it. Whoever still had the old shortcut from the start gets the new one; one they chose themselves stays.

**File search is on from the start, in the launcher too.** The owner asked for it; the original has it off.

**The blur is our own.** Ajar takes a small picture of what is behind its window, blurs it and draws it there. Every blur Windows offers comes out black
where its compositor holds effects to be too much for the graphics card, and it tells no program so. So Translucent also works with Windows' transparency off.
The picture is taken as the window opens. The notes, which stay open, take a new one each time they get or lose the focus.
The page and the glass behind it fade with one time and one curve, and nothing behind the page moves by itself.

**Animations off means none.** The switch alone decides, for our own motion and for what Windows adds to our windows.

**Phosphor instead of Lucide.** Outlines for lists and menus, filled shapes on coloured tiles, all from one family.

**One corner for buttons and input fields in Settings.** That of a menu's row, where the original has capsules. The owner's wish, and in Settings only:
everything else keeps the original's shapes.
