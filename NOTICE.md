# Notices

Ajar is an unofficial Windows port based on [Tinycast](https://github.com/abue-ammar/tinycast),
Copyright (C) 2026 Abue Ammar, licensed under the GNU Affero General Public License v3.0.
It was changed in 2026: rewritten in Rust and TypeScript for Windows 11, under a new name and logo.
Ajar is not made, endorsed or supported by Tinycast's author.

Ajar as a whole is licensed under AGPL-3.0-or-later; see [LICENSE](LICENSE).

## Rooms: window rooms, their layouts and the layout preview

Rooms adapt code from **Rooms** by Sara Gordić, <https://github.com/saragordic/rooms>, by way of Tinycast.
Every adapted file says so on its first line: `crates/core/src/window_management/rooms/`,
`crates/app/src/window_rooms.rs`, `crates/app/src/screens/rooms.rs` and `ui/src/preview/`.
Its licence requires this notice to travel with the work:

```
MIT License

Copyright (c) 2026 Sara Gordić

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Bundled assets

- **Inter**, Copyright The Inter Project Authors, SIL Open Font License 1.1.
- **Lucide**, Copyright Lucide Contributors, ISC License. Parts derive from Feather, MIT License,
  Copyright Cole Bemis.
- **Twemoji Country Flags** (`ui/fonts/TwemojiCountryFlags.woff2`), made by TalkJS for
  country-flag-emoji-polyfill (MIT) from Twemoji's drawings, Copyright Twitter, Inc and other
  contributors, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

## Brand marks: `ui/src/brands/*.svg`

Sixteen monochrome template SVGs, ~300 B–2 KB each, drawn beside a model's name in the model
picker and the chat header, and beside a provider in Settings, so a route is recognisable at a
glance.

Every mark is the trademark of the company it identifies. Ajar uses them only to name that
company's own models inside its own UI. No affiliation, sponsorship or endorsement is implied, and
none of these companies has reviewed or approved Ajar.

### Simple Icons: thirteen marks

`claude`, `cursor`, `deepseek`, `gemini`, `kimi`, `meta`, `minimax`, `mistral`, `openai`,
`openrouter`, `perplexity`, `qwen` and `x`, from <https://github.com/simple-icons/simple-icons>.

The Simple Icons **project** is released under CC0 1.0 Universal. Its own disclaimer is explicit
that this does not extend to every mark the project carries: the icons depict third-party brands
whose trademarks stay with their owners, and the absence of licence data for a given icon does not
imply the icon is unlicensed. Anyone redistributing Ajar, or reusing these files from it,
should read the disclaimer and satisfy themselves about the brands involved:
<https://github.com/simple-icons/simple-icons/blob/develop/DISCLAIMER.md>.

### Lobe Icons: two marks

`grok` and `zai`, from <https://github.com/lobehub/lobe-icons>, which is MIT licensed. Its licence requires
this notice to travel with the work:

```
MIT License

Copyright (c) 2023 LobeHub

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### OpenCode: one mark

`opencode`, drawn after the mark in <https://github.com/sst/opencode>, which is MIT licensed: the
frame and the dimmer block inside it, as its own favicon has them. Its licence requires this notice
to travel with the work:

```
MIT License

Copyright (c) 2025 opencode

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Bundled data

- **Time zone cities**, from the IANA time zone database's `zone.tab`, public domain.
- **Emoji and symbol names, keywords and order** (`crates/core/data/emoji/`), taken from Tinycast, which
  builds them from the Unicode emoji data and the Unicode CLDR annotations. Copyright © Unicode, Inc.,
  [Unicode License v3](https://www.unicode.org/license.txt).
- **Currency and region names**, from the Unicode CLDR, Copyright Unicode, Inc., Unicode License v3.
- **Ingredient weights**, grams per cup from USDA FoodData Central, public domain (CC0 1.0).

Weather in the launcher's widget comes from [MET Norway](https://api.met.no/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/),
and the search for its city from [Open-Meteo](https://open-meteo.com/) with data by [GeoNames](https://www.geonames.org/), CC BY 4.0. Both are
asked only when that widget is used.
Exchange rates come from Coinbase's public rate table when a calculation needs them, and are not redistributed.
