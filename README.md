<img src="brand/logo.svg" width="96" alt="">

# Ajar

Every app, already ajar.

Ajar is a launcher for Windows 11. It is being built and is not ready to use: [PARITY.md](PARITY.md) lists what works.

**Ajar is an unofficial port based on [Tinycast](https://github.com/abue-ammar/tinycast)**, the open-source macOS
launcher, Copyright (C) 2026 Abue Ammar. It was changed in 2026 to run on Windows. It is not made, endorsed or
supported by the author of Tinycast.

## Build

You need Windows 11, [Rust](https://rustup.rs) and [Node 22](https://nodejs.org).

```powershell
npm ci
npm run build:ui
cargo build --release -p ajar --features custom-protocol
```

`npm run dev:core` serves the interface to a browser against a made-up computer, on any system.

## Licence

[AGPL-3.0-or-later](LICENSE). [NOTICE.md](NOTICE.md) lists the work of others that Ajar includes.
