//! What dictation needs from the PC: a microphone, the volume of what plays, and the program that turns speech into
//! text. Sound is only ever in memory.

use crate::{process, Error, Result};
use ajar_core::dictation::wire::{self, Request, Response, Status};
use ajar_core::dictation::Failure;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Listens until it is dropped.
pub trait Microphone: Send {
    /// A headset that switches its sound over when its microphone is used.
    fn is_bluetooth(&self) -> bool {
        false
    }
}
/// Hears samples as they come: 16 kHz, one channel, from -1 to 1.
pub type Listener = Box<dyn FnMut(&[f32]) + Send>;

/// The volume of one output, which stays that one's when another becomes the default.
pub trait SoundOutput {
    fn id(&self) -> String;
    fn level(&self) -> Result<f32>;
    fn set_level(&self, level: f32) -> Result<()>;
}

pub trait Transcriber: Send + Sync {
    /// Loads the model first if it has to. One recording at a time.
    fn transcribe(&self, samples: &[f32], request: &Request) -> std::result::Result<String, Failure>;
    /// Ends the program, whatever it is doing. It can't be used after that.
    fn end(&self);
}

pub const PROGRAM: &str = "ajar-dictation";

/// The program of its own that holds the model.
pub struct Worker {
    pipes: Mutex<(ChildStdin, ChildStdout)>,
    child: Arc<Mutex<Child>>,
}
impl Worker {
    /// It lies beside our own program.
    pub fn beside_us() -> Result<Self> {
        let folder = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
        let program: PathBuf = folder.unwrap_or_default().join(format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX));
        Self::start(&program, &[])
    }
    pub fn start(program: &Path, words: &[&str]) -> Result<Self> {
        let mut c = process::quiet(program);
        let mut child = c.args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| Error(Failure::Unavailable.message()))?;
        let pipes = child.stdin.take().zip(child.stdout.take()).ok_or_else(|| Error(Failure::Unavailable.message()))?;
        Ok(Self { pipes: Mutex::new(pipes), child: Arc::new(Mutex::new(child)) })
    }
    fn ask(&self, samples: &[f32], request: &Request) -> Option<String> {
        let mut pipes = self.pipes.lock().ok()?;
        let (to, from) = &mut *pipes;
        let mut answers = |status| wire::read::<Response>(from).ok()?.filter(|r| r.id == request.id && r.status == status);
        wire::write(to, request).ok()?;
        answers(Status::Ready)?;
        for part in samples.chunks(16 * 1024) {
            to.write_all(&part.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<_>>()).ok()?;
        }
        to.flush().ok()?;
        answers(Status::Result).map(|r| r.text)
    }
}
impl Transcriber for Worker {
    fn transcribe(&self, samples: &[f32], request: &Request) -> std::result::Result<String, Failure> {
        if samples.is_empty() || samples.len() != request.sample_count || samples.len() > wire::MAXIMUM_SAMPLES {
            return Err(Failure::Unavailable);
        }
        // One that hangs is ended, which closes its pipes and with them the wait.
        let patience = Duration::from_secs(60 + (samples.len() / wire::SAMPLE_RATE * 2) as u64);
        let (done, waits) = channel::<()>();
        let child = self.child.clone();
        std::thread::spawn(move || {
            if waits.recv_timeout(patience) == Err(RecvTimeoutError::Timeout) {
                kill(&child);
            }
        });
        let said = self.ask(samples, request);
        drop(done);
        said.map(|t| t.trim().to_owned()).ok_or(Failure::Unavailable)
    }
    fn end(&self) {
        kill(&self.child);
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.end();
    }
}
fn kill(child: &Mutex<Child>) {
    let mut child = child.lock().unwrap_or_else(|e| e.into_inner());
    let _ = child.kill();
    let _ = child.wait();
}
