//! A console nobody sees. Programs write line by line to one, in order and in colour; into a pipe they would not.

use super::wide;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{Result, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Console::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;

const SIZE: COORD = COORD { X: 120, Y: 60 };
/// How long a stopped command may take to leave by itself.
const GRACE: Duration = Duration::from_secs(2);
/// Windows' way to say that no answer will come. Once for each question it may ask.
const NO_ANSWER: &str = "\x1a\r";

pub enum Ended {
    /// Nothing came for a while.
    Quiet,
    /// Nothing will come any more.
    Closed,
}

pub struct Console {
    output: Receiver<Vec<u8>>,
    process: usize,
    stopper: Stopper,
}
/// Reaches the command and everything it started.
#[derive(Clone)]
pub struct Stopper {
    job: Arc<OwnedHandle>,
    input: Arc<Mutex<File>>,
}
fn raw(h: &OwnedHandle) -> HANDLE {
    HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(h) as *mut c_void)
}
fn owned(h: HANDLE) -> OwnedHandle {
    unsafe { OwnedHandle::from_raw_handle(h.0 as _) }
}
impl Stopper {
    /// Asks as Ctrl C would, and ends whatever ignores it.
    pub fn stop(&self) {
        let this = self.clone();
        std::thread::spawn(move || {
            let _ = this.input.lock().unwrap().write_all(b"\x03");
            std::thread::sleep(GRACE);
            this.end();
        });
    }
    fn end(&self) {
        let _ = unsafe { TerminateJobObject(raw(&self.job), 1) };
    }
}

/// One command line that Windows' programs split into the same words again.
fn command_line(words: &[String]) -> String {
    let quote = |word: &String| {
        if !word.is_empty() && !word.contains([' ', '\t', '\n', '"']) {
            return word.clone();
        }
        let (mut out, mut slashes) = (String::from("\""), 0);
        for c in word.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    // Each slash before a quote counts double, and one more keeps the quote itself.
                    out.push_str(&"\\".repeat(slashes + 1));
                    slashes = 0;
                }
                _ => slashes = 0,
            }
            out.push(c);
        }
        out.push_str(&"\\".repeat(slashes));
        out + "\""
    };
    words.iter().map(quote).collect::<Vec<_>>().join(" ")
}
/// Our own environment with `more` in it, as `CreateProcessW` reads one.
fn environment(more: &[(String, String)]) -> Vec<u16> {
    // By capitals, for Windows takes names that differ only there for one.
    let mut all = BTreeMap::new();
    let ours = std::env::vars_os().map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned()));
    for (k, v) in ours.chain(more.iter().cloned()) {
        all.insert(k.to_uppercase(), format!("{k}={v}"));
    }
    all.values().flat_map(|line| wide(line)).chain([0]).collect()
}

impl Console {
    pub fn start(words: &[String], more: &[(String, String)], folder: &str) -> Result<Self> {
        unsafe {
            let (mut their_in, mut our_in, mut our_out, mut their_out) = Default::default();
            CreatePipe(&mut their_in, &mut our_in, None, 0)?;
            let (their_in, our_in) = (owned(their_in), owned(our_in));
            CreatePipe(&mut our_out, &mut their_out, None, 0)?;
            let (our_out, their_out) = (owned(our_out), owned(their_out));
            let screen = CreatePseudoConsole(SIZE, raw(&their_in), raw(&their_out), 0)?;
            drop((their_in, their_out));
            let started = spawn(screen, words, more, folder);
            let (process, job) = match started {
                Ok(made) => made,
                Err(e) => {
                    ClosePseudoConsole(screen);
                    return Err(e);
                }
            };
            let mut input = File::from(our_in);
            let _ = input.write_all(NO_ANSWER.repeat(16).as_bytes());
            let input = Arc::new(Mutex::new(input));
            let (tx, output) = channel();
            let mut from = File::from(our_out);
            let answers = input.clone();
            std::thread::spawn(move || {
                let mut buffer = vec![0; 16 * 1024];
                while let Ok(n @ 1..) = from.read(&mut buffer) {
                    // Newer consoles ask what kind of terminal this is and wait for the answer.
                    if buffer[..n].windows(3).any(|w| w == b"\x1b[c") {
                        let _ = answers.lock().unwrap().write_all(b"\x1b[?61c");
                    }
                    // Read to the end even when nobody listens: the console closes only then.
                    let _ = tx.send(buffer[..n].to_vec());
                }
            });
            let (waits, closes) = (process.0 as usize, screen.0);
            std::thread::spawn(move || {
                WaitForSingleObject(HANDLE(waits as _), INFINITE);
                // Hands over what is still painted, then ends the reading above.
                ClosePseudoConsole(HPCON(closes));
            });
            Ok(Self { output, process: process.0 as usize, stopper: Stopper { job: Arc::new(owned(job)), input } })
        }
    }
    pub fn width(&self) -> usize {
        SIZE.X as usize
    }
    pub fn height(&self) -> usize {
        SIZE.Y as usize
    }
    pub fn stopper(&self) -> Stopper {
        self.stopper.clone()
    }
    /// The next bytes it prints. Waits for them no longer than `patience`, or for as long as it takes.
    pub fn read(&self, patience: Option<Duration>) -> std::result::Result<Vec<u8>, Ended> {
        match patience {
            None => self.output.recv().map_err(|_| Ended::Closed),
            Some(patience) => self.output.recv_timeout(patience).map_err(|e| match e {
                RecvTimeoutError::Timeout => Ended::Quiet,
                RecvTimeoutError::Disconnected => Ended::Closed,
            }),
        }
    }
    /// Once everything is read.
    pub fn status(self) -> i32 {
        let process = HANDLE(self.process as _);
        let mut code = 1;
        unsafe {
            WaitForSingleObject(process, INFINITE);
            let _ = GetExitCodeProcess(process, &mut code);
        }
        code as i32
    }
}
impl Drop for Console {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(HANDLE(self.process as _)) };
    }
}

unsafe fn spawn(screen: HPCON, words: &[String], more: &[(String, String)], folder: &str) -> Result<(HANDLE, HANDLE)> {
    let mut size = 0;
    let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
    let mut space = vec![0usize; size.div_ceil(size_of::<usize>())];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(space.as_mut_ptr() as _);
    InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
    let kind = PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize;
    UpdateProcThreadAttribute(list, 0, kind, Some(screen.0 as *const c_void), size_of::<HPCON>(), None, None)?;
    let mut info = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
    info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    // Without this it would write to whatever we were started with ourselves.
    info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    let (mut line, block, folder) = (wide(&command_line(words)), environment(more), wide(folder));
    let mut made = PROCESS_INFORMATION::default();
    let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED;
    let started = CreateProcessW(
        None,
        Some(PWSTR(line.as_mut_ptr())),
        None,
        None,
        false,
        flags,
        Some(block.as_ptr() as *const c_void),
        PCWSTR(folder.as_ptr()),
        &info.StartupInfo,
        &mut made,
    );
    DeleteProcThreadAttributeList(list);
    started?;
    // Before its first step, so nothing it starts is left out.
    let job = CreateJobObjectW(None, None);
    if let Ok(job) = &job {
        let _ = AssignProcessToJobObject(*job, made.hProcess);
    }
    ResumeThread(made.hThread);
    let _ = CloseHandle(made.hThread);
    Ok((made.hProcess, job?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn words_stay_words() {
        let line = |words: &[&str]| super::command_line(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        assert_eq!(line(&["a", "b c", ""]), r#"a "b c" """#);
        assert_eq!(line(&[r#"say "hi""#, r"C:\a b\", r#"\""#]), r#""say \"hi\"" "C:\a b\\" "\\\"""#);
    }
}
