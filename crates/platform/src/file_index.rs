//! Makes the file index and opens it. The making runs in a process of its own, so every byte a crawl
//! takes is given back when that process ends.

use crate::disk::LocalDisk;
use ajar_core::files::crawl::{crawl, Progress};
use ajar_core::files::snapshot::{self, Snapshot};
use ajar_core::files::{Policy, Request};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::Ordering;

/// `ajar.exe --index <file> <request>` makes an index and ends.
pub const FLAG: &str = "--index";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Built,
    /// No folder could be listed.
    Unavailable,
    Failed,
}
impl Outcome {
    pub fn code(self) -> i32 {
        match self {
            Self::Built => 0,
            Self::Unavailable => 66,
            Self::Failed => 1,
        }
    }
    pub fn from_code(code: Option<i32>) -> Self {
        match code {
            Some(0) => Self::Built,
            Some(66) => Self::Unavailable,
            _ => Self::Failed,
        }
    }
}

/// Writes beside `out` first, so an index is whole or not there.
pub fn build(request: Request, out: &Path, progress: &Progress) -> Outcome {
    let policy = Policy::new(request);
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let Some((roots, listings)) = crawl(&LocalDisk, &policy, workers, progress) else {
        return Outcome::Unavailable;
    };
    let part = out.with_extension("partial");
    let write = || -> std::io::Result<()> {
        if let Some(folder) = out.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut file = BufWriter::new(std::fs::File::create(&part)?);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        snapshot::write(listings, &roots, policy.fingerprint, now, &mut file)?;
        file.flush()?;
        drop(file);
        std::fs::rename(&part, out)
    };
    match write() {
        Ok(()) => Outcome::Built,
        Err(_) => {
            let _ = std::fs::remove_file(&part);
            Outcome::Failed
        }
    }
}

/// The helper process: prints how many it has listed every 100 ms, and answers its exit code.
pub fn run_helper(out: &str, request: &str) -> i32 {
    let Ok(request) = serde_json::from_str(request) else {
        return 2;
    };
    let progress = std::sync::Arc::new(Progress::default());
    let shown = progress.clone();
    std::thread::spawn(move || loop {
        // Nobody reading means nobody waits for this index.
        if writeln!(std::io::stdout(), "{}", shown.listed.load(Ordering::Relaxed)).is_err() {
            shown.cancelled.store(true, Ordering::Relaxed);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    });
    let outcome = build(request, Path::new(out), &progress);
    let _ = writeln!(std::io::stdout(), "{}", progress.listed.load(Ordering::Relaxed));
    outcome.code()
}

pub fn open(path: &Path) -> Option<Snapshot> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: the file is only ever replaced whole under another name, never written in place.
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    Snapshot::open(Box::new(map))
}
