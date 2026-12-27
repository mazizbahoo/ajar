//! The programs extensions need, where the user has none: which exact file, and proof that it is that one.

use sha2::{Digest, Sha256};
use std::io::Read;

/// The oldest Node whose parts the host and today's extensions rely on.
pub const OLDEST_NODE: u32 = 20;
pub const NODE_VERSION: &str = "26.15.1";
/// Of `node-v<version>-<this>.zip`, from the list Node's makers sign.
const NODE: [(&str, &str); 2] = [
    ("win-x64", "d2547f11d5f9b9d227c73ae32ce7c47ea9acfdf1fe77421268909c5e0c37de1e"),
    ("win-arm64", "41319cc1ed09ff2ec785fcc23343867d03e9479c5ebed3546a7fa50fb220729a"),
];
pub const ESBUILD_VERSION: &str = "0.28.2";
/// Of the npm package `@esbuild/<this>`, whose SHA-512 is the one npm's registry names.
const ESBUILD: [(&str, &str); 2] = [
    ("win32-x64", "7286c3611b6f1f4c4d9ec90adcbc478407ff0d28ead96567f361d53e67613e19"),
    ("win32-arm64", "b3cffeaa165134f7da679c8619266953afd5f41641a254615a57e757f67c7336"),
];
fn own<T: Copy>(all: [(&'static str, T); 2]) -> (&'static str, T) {
    all[usize::from(cfg!(target_arch = "aarch64"))]
}

pub struct Download {
    pub url: String,
    sum: &'static str,
}
impl Download {
    pub fn node() -> Self {
        let (kind, sum) = own(NODE);
        Self { url: format!("https://nodejs.org/dist/v{NODE_VERSION}/node-v{NODE_VERSION}-{kind}.zip"), sum }
    }
    pub fn esbuild() -> Self {
        let (kind, sum) = own(ESBUILD);
        Self { url: format!("https://registry.npmjs.org/@esbuild/{kind}/-/{kind}-{ESBUILD_VERSION}.tgz"), sum }
    }
    /// Whether these bytes are the ones that were chosen when this was built.
    pub fn is(&self, bytes: &[u8]) -> bool {
        let sum: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        sum == self.sum
    }
}

/// The first number of `v22.4.0`.
pub fn major(version: &str) -> Option<u32> {
    version.trim().strip_prefix('v')?.split('.').next()?.parse().ok()
}

/// One file of a `.tgz`, which is all we want of npm's packages.
pub fn from_tgz(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut all = vec![];
    flate2::read::GzDecoder::new(bytes).take(200 << 20).read_to_end(&mut all).ok()?;
    let mut at = 0;
    while let Some(head) = all.get(at..at + 512) {
        let word = |from: usize, to: usize| String::from_utf8_lossy(&head[from..to]).trim_matches(['\0', ' ']).to_owned();
        let own = word(0, 100);
        if own.is_empty() {
            return None;
        }
        let size = usize::from_str_radix(&word(124, 136), 8).ok()?;
        if own == name {
            return all.get(at + 512..at + 512 + size).map(<[u8]>::to_vec);
        }
        at += 512 + size.div_ceil(512) * 512;
    }
    None
}

/// What esbuild is told, for the same outcome as Raycast's own tool: one file for each command, with everything in it
/// but what the host brings.
pub fn build_words(entries: &[String], to: &str) -> Vec<String> {
    let fixed = [
        "--bundle", "--platform=node", "--format=cjs", "--target=node20", "--minify-syntax", "--log-level=warning", "--external:react",
        "--external:react/jsx-runtime", "--external:react/jsx-dev-runtime", "--external:@raycast/api", "--jsx=automatic",
        // Parts in another language have a program of their own, which only Raycast's tool builds. Asked for as the rest is, for the
        // host to say so once one is used.
        "--external:swift:*", "--external:rust:*", "--supported:dynamic-import=false",
    ];
    entries.iter().cloned().chain(fixed.map(String::from)).chain([format!("--outdir={to}")]).collect()
}
/// A command's source, by the names Raycast's tool looks for.
pub fn entry_of(folder: &std::path::Path, command: &str) -> Option<std::path::PathBuf> {
    let all = ["tsx", "ts", "jsx", "js"].map(|e| folder.join("src").join(format!("{command}.{e}")));
    all.into_iter().find(|p| p.is_file())
}
