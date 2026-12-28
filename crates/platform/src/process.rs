//! Programs that work for us: one that is talked to line by line, and one that runs to its end.

use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

fn command(program: &Path, folder: &Path) -> Command {
    let mut c = quiet(program);
    c.current_dir(folder);
    c
}

/// One without a console window, in the folder we are in ourselves.
pub fn quiet(program: &Path) -> Command {
    let mut c = Command::new(program);
    hide(&mut c);
    c
}
#[cfg(windows)]
fn hide(c: &mut Command) {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000);
}
#[cfg(not(windows))]
fn hide(_: &mut Command) {}

/// How to start a program that is talked to.
#[derive(Clone, Debug, Default)]
pub struct Start {
    pub program: PathBuf,
    pub words: Vec<String>,
    pub folder: PathBuf,
    /// Variables beside those we have ourselves.
    pub variables: Vec<(String, String)>,
    pub without: Vec<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Line(String),
    /// A line without an end. The program is made to go.
    TooLong,
    /// Its status, if it has one, and what it said last on the side.
    Ended { status: Option<i32>, said: String },
}
/// No line of any protocol we speak is longer.
const MOST_IN_A_LINE: u64 = 8 * 1024 * 1024;

/// What the program needs beside itself, such as the Node next to npm.
fn path_with(program: &Path) -> Option<std::ffi::OsString> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let all = std::iter::once(program.parent()?.to_path_buf()).chain(std::env::split_paths(&path));
    std::env::join_paths(all).ok()
}

/// A program that is up until it is dropped.
pub struct Talk {
    lines: Option<Arc<Sender<String>>>,
    child: Arc<Mutex<Child>>,
    /// What it starts stays when it goes.
    #[cfg(unix)]
    alone: bool,
    #[cfg(windows)]
    job: Option<crate::windows::job::Job>,
}
/// Speaks to the program without keeping it up.
#[derive(Clone)]
pub struct Voice(Weak<Sender<String>>);
impl Voice {
    pub fn say(&self, line: String) {
        if let Some(lines) = self.0.upgrade() {
            let _ = lines.send(line);
        }
    }
}
impl Talk {
    /// `heard` gets every line it prints and then None, on a thread of its own. The apps it opens outlive it.
    pub fn start(program: &Path, words: &[&OsStr], folder: &Path, mut heard: impl FnMut(Option<String>, &Voice) + Send + 'static) -> std::io::Result<Self> {
        let mut c = command(program, folder);
        Self::of(c.args(words), true, move |what, voice| match what {
            Heard::Line(line) => heard(Some(line), voice),
            Heard::TooLong => {}
            Heard::Ended { .. } => heard(None, voice),
        })
    }
    /// The same with its own variables, and with how it ended.
    pub fn open(start: &Start, heard: impl FnMut(Heard, &Voice) + Send + 'static) -> std::io::Result<Self> {
        let mut c = command(&start.program, &start.folder);
        c.args(&start.words);
        c.envs(path_with(&start.program).map(|path| ("PATH", path)));
        c.envs(start.variables.iter().map(|(name, value)| (name, value)));
        start.without.iter().for_each(|name| _ = c.env_remove(name));
        Self::of(&mut c, false, heard)
    }
    fn of(c: &mut Command, alone: bool, mut heard: impl FnMut(Heard, &Voice) + Send + 'static) -> std::io::Result<Self> {
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(c, 0);
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        #[cfg(windows)]
        let job = crate::windows::job::Job::of(&child, alone);
        let (mut input, output) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let mut aside = child.stderr.take().unwrap();
        let said = Arc::new(Mutex::new(Vec::<u8>::new()));
        let saying = said.clone();
        let (whole, all_said) = channel::<()>();
        std::thread::spawn(move || {
            // Gone with this thread, which tells that all is read.
            let _whole = whole;
            let mut part = [0; 4096];
            while let Ok(n @ 1..) = aside.read(&mut part) {
                let mut said = saying.lock().unwrap();
                said.extend(&part[..n]);
                let over = said.len().saturating_sub(16_384);
                said.drain(..over);
            }
        });
        let child = Arc::new(Mutex::new(child));
        let ending = child.clone();
        let (lines, waiting) = channel::<String>();
        let lines = Arc::new(lines);
        let voice = Voice(Arc::downgrade(&lines));
        // Written elsewhere, for a program that is busy doesn't read and must not hold us up.
        std::thread::spawn(move || {
            for line in waiting {
                if input.write_all(line.as_bytes()).and_then(|()| input.write_all(b"\n")).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            let mut line = vec![];
            while matches!((&mut output).take(MOST_IN_A_LINE).read_until(b'\n', &mut line), Ok(n) if n > 0) {
                if line.len() as u64 == MOST_IN_A_LINE && !line.ends_with(b"\n") {
                    let _ = ending.lock().unwrap().kill();
                    heard(Heard::TooLong, &voice);
                    break;
                }
                let text = String::from_utf8_lossy(&line).trim_end().to_owned();
                line.clear();
                if !text.is_empty() {
                    heard(Heard::Line(text), &voice);
                }
            }
            drop(output);
            // Its output is closed; it goes by itself in a moment, or when we are dropped.
            let status = loop {
                match ending.lock().unwrap().try_wait() {
                    Ok(None) => {}
                    Ok(Some(status)) => break status.code(),
                    Err(_) => break None,
                }
                std::thread::sleep(Duration::from_millis(10));
            };
            // Something it left behind may hold this open for good, so not for ever.
            let _ = all_said.recv_timeout(Duration::from_millis(500));
            let said = String::from_utf8_lossy(&said.lock().unwrap()).trim().to_owned();
            heard(Heard::Ended { status, said }, &voice);
        });
        Ok(Self {
            lines: Some(lines),
            child,
            #[cfg(unix)]
            alone,
            #[cfg(windows)]
            job,
        })
    }
    pub fn say(&self, line: String) {
        if let Some(lines) = &self.lines {
            let _ = lines.send(line);
        }
    }
    /// Nothing more is said. It goes on until it is done.
    pub fn finish(&mut self) {
        self.lines = None;
    }
    pub fn voice(&self) -> Voice {
        Voice(self.lines.as_ref().map(Arc::downgrade).unwrap_or_default())
    }
    pub fn id(&self) -> u32 {
        self.child.lock().unwrap().id()
    }
}
impl Drop for Talk {
    /// It is told by the end of its input, and made to go when it doesn't.
    fn drop(&mut self) {
        self.lines = None;
        let child = self.child.clone();
        #[cfg(unix)]
        let alone = self.alone;
        #[cfg(windows)]
        let _job = self.job.take();
        std::thread::spawn(move || {
            // What it started goes with it.
            #[cfg(windows)]
            let _job = _job;
            for _ in 0..20 {
                if !matches!(child.lock().unwrap().try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let mut child = child.lock().unwrap();
            #[cfg(unix)]
            if !alone {
                let _ = Command::new("kill").args(["-9", "--", &format!("-{}", child.id())]).status();
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

/// Runs a program and everything it starts to the end, or until `stop` is set. Answers whether it went well and what it
/// printed last.
pub fn run(program: &Path, words: &[&OsStr], folder: &Path, stop: &AtomicBool) -> std::io::Result<(bool, String)> {
    let mut c = command(program, folder);
    // Some of these ask questions, which nobody would see.
    c.args(words).env("CI", "1");
    // A newer Yarn puts packages where other tools look for them only when it is told to.
    c.env("YARN_NODE_LINKER", "node-modules").env("YARN_ENABLE_IMMUTABLE_INSTALLS", "false");
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c.envs(path_with(program).map(|path| ("PATH", path)));
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn()?;
    #[cfg(windows)]
    let _job = crate::windows::job::Job::of(&child, false);
    let tail = Arc::new(Mutex::new(Vec::<u8>::new()));
    let read = |mut from: Box<dyn Read + Send>| {
        let tail = tail.clone();
        std::thread::spawn(move || {
            let mut part = [0; 8192];
            while let Ok(n @ 1..) = from.read(&mut part) {
                let mut tail = tail.lock().unwrap();
                tail.extend(&part[..n]);
                let over = tail.len().saturating_sub(16_384);
                tail.drain(..over);
            }
        })
    };
    let readers = [read(Box::new(child.stdout.take().unwrap())), read(Box::new(child.stderr.take().unwrap()))];
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if stop.load(Ordering::SeqCst) {
            #[cfg(unix)]
            let _ = Command::new("kill").args(["-9", "--", &format!("-{}", child.id())]).status();
            #[cfg(windows)]
            drop(_job);
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    readers.into_iter().for_each(|r| drop(r.join()));
    let text = String::from_utf8_lossy(&tail.lock().unwrap()).trim().to_owned();
    Ok((status.success(), text))
}

/// Where a tool is. `folders` are looked through first, then the PATH, then where installers put such tools.
pub fn find(name: &str, folders: &[String]) -> Option<PathBuf> {
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let home = env("USERPROFILE").or_else(|| env("HOME")).unwrap_or_default();
    let own = folders.iter().map(|f| match f.strip_prefix('~') {
        Some(rest) => home.join(rest.trim_start_matches(['/', '\\'])),
        None => f.into(),
    });
    let path = std::env::var_os("PATH").unwrap_or_default();
    let usual = [
        ("ProgramFiles", "nodejs"),
        ("ProgramFiles", "Volta"),
        ("ProgramFiles", "Yarn\\bin"),
        ("ProgramData", "chocolatey\\bin"),
        ("NVM_SYMLINK", ""),
        ("APPDATA", "npm"),
        ("PNPM_HOME", ""),
        ("LOCALAPPDATA", "pnpm"),
        ("LOCALAPPDATA", "Volta\\bin"),
        ("LOCALAPPDATA", "Yarn\\bin"),
        ("LOCALAPPDATA", "mise\\shims"),
        ("LOCALAPPDATA", "Microsoft\\WinGet\\Links"),
        ("USERPROFILE", ".bun\\bin"),
        ("USERPROFILE", ".volta\\bin"),
        ("USERPROFILE", "scoop\\shims"),
        ("USERPROFILE", ".asdf\\shims"),
        ("USERPROFILE", "AppData\\Roaming\\fnm\\aliases\\default"),
    ];
    let usual = usual.iter().filter_map(|(base, rest)| Some(if rest.is_empty() { env(base)? } else { env(base)?.join(rest) }));
    let names: Vec<String> = if cfg!(windows) { ["exe", "cmd", "bat"].map(|e| format!("{name}.{e}")).into() } else { vec![name.into()] };
    let all = own.chain(std::env::split_paths(&path)).chain(usual);
    // A relative folder would be looked for wherever we happen to run.
    all.filter(|f| f.is_absolute()).flat_map(|f| names.iter().map(move |n| f.join(n)).collect::<Vec<_>>()).find(|p| p.is_file())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Instant;

    fn words<'a>(all: &'a [&'a str]) -> Vec<&'a OsStr> {
        all.iter().map(OsStr::new).collect()
    }
    #[test]
    fn a_program_is_talked_to_and_goes_when_we_do() {
        let (told, heard) = channel();
        let sh = find("sh", &[]).unwrap();
        let talk = Talk::start(&sh, &words(&["-c", "while read l; do echo \"got $l\"; done; echo bye"]), Path::new("/"), move |l, _| drop(told.send(l))).unwrap();
        talk.say("one".into());
        assert_eq!(heard.recv().unwrap().as_deref(), Some("got one"));
        drop(talk);
        assert_eq!(heard.recv().unwrap().as_deref(), Some("bye"));
        assert_eq!(heard.recv().unwrap(), None);
    }
    #[test]
    fn a_program_has_its_variables_and_tells_how_it_ended() {
        let (told, heard) = channel();
        let start = Start {
            program: find("sh", &[]).unwrap(),
            words: ["-c", "echo $OWN; echo oh no >&2; exit 3"].map(String::from).into(),
            folder: "/".into(),
            variables: vec![("OWN".into(), "mine".into())],
            without: vec![],
        };
        let _talk = Talk::open(&start, move |what, _| drop(told.send(what))).unwrap();
        assert_eq!(heard.recv().unwrap(), Heard::Line("mine".into()));
        assert_eq!(heard.recv().unwrap(), Heard::Ended { status: Some(3), said: "oh no".into() });
    }
    #[test]
    fn a_program_that_will_not_go_is_ended() {
        let (told, heard) = channel();
        let talk = Talk::start(&find("sleep", &[]).unwrap(), &words(&["60"]), Path::new("/"), move |l, _| drop(told.send(l))).unwrap();
        drop(talk);
        assert_eq!(heard.recv_timeout(Duration::from_secs(10)).unwrap(), None);
    }
    #[test]
    fn a_run_tells_how_it_went_and_can_be_stopped() {
        let sh = find("sh", &[]).unwrap();
        let never = AtomicBool::new(false);
        assert_eq!(run(&sh, &words(&["-c", "echo out; echo err >&2"]), Path::new("/"), &never).unwrap().0, true);
        assert_eq!(run(&sh, &words(&["-c", "echo no; exit 3"]), Path::new("/"), &never).unwrap(), (false, "no".into()));
        let (stop, start) = (AtomicBool::new(true), Instant::now());
        // The one it started goes with it, or its output would keep us waiting.
        assert!(run(&sh, &words(&["-c", "sleep 60 & wait"]), Path::new("/"), &stop).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    #[test]
    fn a_folder_of_ones_own_is_looked_through_first() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sh"), "").unwrap();
        assert_eq!(find("sh", &[dir.path().to_str().unwrap().into()]), Some(dir.path().join("sh")));
        assert_eq!(find("no-such-tool-anywhere", &["relative".into()]), None);
    }
}
