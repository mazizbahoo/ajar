# Extensions

Ajar runs extensions made for Raycast. The original's extension runtime is private, so ours is written from its docs, the
public `@raycast/api` types and real extensions. No code comes from Raycast's app.

Extensions run with your own permissions: they can read your files and use the network. Install the ones you trust.

## Tested on Windows

`scripts/windows/extensions.mjs` installs each of these from the Raycast Store into the real app on Windows, runs one command,
types into it and reads what appears. **31 of 35 work.** Last run on 28 December 2026, on a GitHub Actions
`windows-latest` PC. Only the command named here was run, not every command of the extension, and nothing that needs an account.

| Extension | Command | Result | Notes |
| --- | --- | --- | --- |
| [gebeto/translate](https://www.raycast.com/gebeto/translate) | Translate | works |  |
| [rolandleth/kill-process](https://www.raycast.com/rolandleth/kill-process) | Kill Process | works |  |
| [vimtor/wikipedia](https://www.raycast.com/vimtor/wikipedia) | Search Page | works |  |
| [thomas/hacker-news](https://www.raycast.com/thomas/hacker-news) | Hacker News | works |  |
| [jmaeso/uuid-generator](https://www.raycast.com/jmaeso/uuid-generator) | View History | not shown to work | Opens, but its history is empty on a PC where it never made a UUID, so nothing proves it |
| [DanielSinclair/base64](https://www.raycast.com/DanielSinclair/base64) | Base64 | works |  |
| [erics118/change-case](https://www.raycast.com/erics118/change-case) | Change Case | works |  |
| [joshuaiz/password-generator](https://www.raycast.com/joshuaiz/password-generator) | Generate Random Password | works |  |
| [vimtor/tailwindcss](https://www.raycast.com/vimtor/tailwindcss) | Search Colors | works |  |
| [mrmartineau/search-npm](https://www.raycast.com/mrmartineau/search-npm) | Search Packages | works |  |
| [thomaslombart/can-i-use](https://www.raycast.com/thomaslombart/can-i-use) | Search Can I Use | works |  |
| [djpowers/devdocs](https://www.raycast.com/djpowers/devdocs) | Search Documentations | works |  |
| [Melvynx/qrcode-generator](https://www.raycast.com/Melvynx/qrcode-generator) | Generate QR Code | works |  |
| [gdsmith/jwt-decoder](https://www.raycast.com/gdsmith/jwt-decoder) | JWT Debugger | works |  |
| [koinzhang/ip-geolocation](https://www.raycast.com/koinzhang/ip-geolocation) | My IP Geolocation | works |  |
| [Kang/myip](https://www.raycast.com/Kang/myip) | My IP | works |  |
| [codedbyjordan/markdown-reference](https://www.raycast.com/codedbyjordan/markdown-reference) | Search Markdown Syntax | works |  |
| [Alex_/http-status-codes](https://www.raycast.com/Alex_/http-status-codes) | Search HTTP Status Codes | works |  |
| [ricoberger/gitmoji](https://www.raycast.com/ricoberger/gitmoji) | Gitmoji | works |  |
| [daniel-stoneuk/gitignore](https://www.raycast.com/daniel-stoneuk/gitignore) | Gitignore | works |  |
| [pernielsentikaer/dad-jokes](https://www.raycast.com/pernielsentikaer/dad-jokes) | Random Dad Joke | works |  |
| [Sn0wye/lucide-icons](https://www.raycast.com/Sn0wye/lucide-icons) | Search Icons | works |  |
| [litomore/simple-icons](https://www.raycast.com/litomore/simple-icons) | Search Brand Icons | works |  |
| [1weiho/svgl](https://www.raycast.com/1weiho/svgl) | Search SVG Logos | not shown to work | Opens, but its logos never came from svgl.app; the cause is not known |
| [marinsokol/phosphor-icons](https://www.raycast.com/marinsokol/phosphor-icons) | Search Phosphor Icons | works |  |
| [pomdtr/tldr](https://www.raycast.com/pomdtr/tldr) | Search TLDR Pages | too slow | Fetches all its pages first, which rarely ends within the half minute we wait. It worked once |
| [destiner/cheatsheets](https://www.raycast.com/destiner/cheatsheets) | Show Cheatsheets | works |  |
| [maggie/xkcd](https://www.raycast.com/maggie/xkcd) | Explore xkcd Comics | works |  |
| [destiner/json-format](https://www.raycast.com/destiner/json-format) | Format JSON | works |  |
| [itsmingjie/word-count](https://www.raycast.com/itsmingjie/word-count) | Count | works |  |
| [koinzhang/world-clock](https://www.raycast.com/koinzhang/world-clock) | Query World Time | works |  |
| [corey_o_neal/emoji-kitchen](https://www.raycast.com/corey_o_neal/emoji-kitchen) | Search Emoji Kitchen | works |  |
| [allenan/regex-tester](https://www.raycast.com/allenan/regex-tester) | Test Regex | works |  |
| [thomas/color-picker](https://www.raycast.com/thomas/color-picker) | Organize Colors | works |  |
| [thomas/visual-studio-code](https://www.raycast.com/thomas/visual-studio-code) | Search Recent Projects | not shown to work | Says it could not load recent projects; the test PC never opened one in VS Code |

## Supported

- **Screens**: `List` and `Grid` with sections, empty views, details and dropdowns; `Detail` with metadata; `Form` with every
  field; `ActionPanel` with sections and submenus.
- **API**: clipboard, `LocalStorage`, `Cache`, `environment`, preferences, toasts, HUDs, alerts, navigation, opening and showing files,
  installed apps, the frontmost app, selected text and files, starting other commands, and signing in with OAuth.
- **Kinds of commands**: with a view, without one, with background refresh, and menu bar commands, which stand in the notification area.
- **Node**: every running command has a Node process of its own, so all of Node's modules are the real ones, `net`, `tls`, streaming
  and writing to a running program included. Node 22 or newer from this PC is used, or a copy from nodejs.org that Ajar gets
  the first time an extension runs.

## Not supported

| What | Why |
| --- | --- |
| `AI`, `BrowserExtension`, `WindowManagement` | Raycast's own services. Using one fails with a message that says so |
| Extensions that need macOS, such as AppleScript | The store view marks those that say so themselves before you install, the rest are marked once installed, and a missing Mac program is named in plain words |
| Swift and Rust parts of an extension built from GitHub | They would need those tools. The store's builds bring their own programs |
| AI tools (`tools/`) | Not shown, as in the original |
