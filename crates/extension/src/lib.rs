//! The program that runs an extension in Node. Its source is under `host`, and `npm run build:host` builds it.

pub const HOST: &str = include_str!(concat!(env!("OUT_DIR"), "/host.cjs"));
