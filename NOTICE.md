# Notices

Ajar, Copyright (C) 2026 Muhammad Aziz Bahoo, is an unofficial Windows port based on Tinycast,
Copyright (C) 2026 [Abue Ammar](https://github.com/abue-ammar/tinycast), licensed under the GNU Affero General Public License v3.0.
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

- **WordNet 3.1** (definitions and synonyms in `crates/core/data/dictionary.bin`), under the WordNet license below.
- **CMU Pronouncing Dictionary** (pronunciations in the same file, turned into IPA), Copyright (C) 1993-2015 Carnegie
  Mellon University, under the license below. Taken from the npm package cmu-pronouncing-dictionary, ISC License,
  Copyright (c) 2015 Zeke Sikelianos.

### WordNet

```
This software and database is being provided to you, the LICENSEE, by
Princeton University under the following license.  By obtaining, using
and/or copying this software and database, you agree that you have
read, understood, and will comply with these terms and conditions.:

Permission to use, copy, modify and distribute this software and
database and its documentation for any purpose and without fee or
royalty is hereby granted, provided that you agree to comply with
the following copyright notice and statements, including the disclaimer,
and that the same appear on ALL copies of the software, database and
documentation, including modifications that you make for internal
use or for distribution.

WordNet 3.1 Copyright 2011 by Princeton University.  All rights reserved.

THIS SOFTWARE AND DATABASE IS PROVIDED "AS IS" AND PRINCETON
UNIVERSITY MAKES NO REPRESENTATIONS OR WARRANTIES, EXPRESS OR
IMPLIED.  BY WAY OF EXAMPLE, BUT NOT LIMITATION, PRINCETON
UNIVERSITY MAKES NO REPRESENTATIONS OR WARRANTIES OF MERCHANT-
ABILITY OR FITNESS FOR ANY PARTICULAR PURPOSE OR THAT THE USE
OF THE LICENSED SOFTWARE, DATABASE OR DOCUMENTATION WILL NOT
INFRINGE ANY THIRD PARTY PATENTS, COPYRIGHTS, TRADEMARKS OR
OTHER RIGHTS.

The name of Princeton University or Princeton may not be used in
advertising or publicity pertaining to distribution of the software
and/or database.  Title to copyright in this software, database and
any associated documentation shall at all times remain with
Princeton University and LICENSEE agrees to preserve same.
```

### CMU Pronouncing Dictionary

```
Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following
   disclaimer. The contents of this file are deemed to be source code.
2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following
   disclaimer in the documentation and/or other materials provided with the distribution.

This work was supported in part by funding from the Defense Advanced Research Projects Agency, the Office of Naval
Research and the National Science Foundation of the United States of America, and by member companies of the Carnegie
Mellon Sphinx Speech Consortium. We acknowledge the contributions of many volunteers to the expansion and improvement
of this dictionary.

THIS SOFTWARE IS PROVIDED BY CARNEGIE MELLON UNIVERSITY ``AS IS'' AND ANY EXPRESSED OR IMPLIED WARRANTIES, INCLUDING,
BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN
NO EVENT SHALL CARNEGIE MELLON UNIVERSITY NOR ITS EMPLOYEES BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS
OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT,
STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN
IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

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

## Dictation models

No speech model comes with the app. Whoever turns dictation on and chooses a model downloads it from the releases of
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache-2.0), which converted these:

- **FastConformer transducer, ten languages** and **Parakeet TDT 0.6B v3**, by NVIDIA,
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- **Qwen3-ASR 0.6B**, by the Qwen team, Apache-2.0.

## Software libraries

The libraries built into the app and their licences are listed in `THIRD-PARTY.txt`, which is made for every release by
`scripts/release/licences.mjs` and lies beside the program.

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
