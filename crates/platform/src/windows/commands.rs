//! Running the user's own commands. Their text and values travel in the environment, never on a command line
//! some shell would read again.

use super::console::{Console, Ended};
use crate::{commands::folder, Run, Stop};
use ajar_core::custom_commands::console::{Decoder, Screen};
use ajar_core::custom_commands::shell::*;
use ajar_core::{brand, tr};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Only shown for a failure, where the last few lines are the whole story.
const MAX_ERRORS: usize = 8 * 1024;
/// Only the last line of it is ever shown.
const MAX_OUTPUT: usize = 4 * 1024;
/// Holds back a flood, and long enough to tell a question from a line still being written.
const FLUSH: Duration = Duration::from_millis(40);
/// As much as one variable of the environment holds.
const MAX_TEXT: usize = 32_000;

struct Start {
    words: Vec<String>,
    environment: Vec<(String, String)>,
    folder: String,
    script: Option<Temporary>,
}
/// Gone from the disk with whoever holds it.
struct Temporary(PathBuf);
impl Temporary {
    fn new(extension: &str) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("{}-command-{}-{n}{extension}", brand::SCHEME, std::process::id());
        Self(std::env::temp_dir().join(name))
    }
    fn tail(&self, limit: usize) -> Option<String> {
        let mut file = File::open(&self.0).ok()?;
        // The whole of it may be larger than the memory. A few bytes more make up for a character that is cut.
        let from = file.metadata().ok()?.len().saturating_sub(limit as u64 + 8);
        file.seek(SeekFrom::Start(from)).ok()?;
        let mut bytes = vec![];
        file.take(limit as u64 + 8).read_to_end(&mut bytes).ok()?;
        if from > 0 {
            let cut = bytes.iter().take(3).take_while(|b| **b & 0xC0 == 0x80).count();
            if std::str::from_utf8(&bytes[cut..]).is_ok() {
                bytes.drain(..cut);
            }
        }
        tail(&readable(bytes), limit)
    }
}
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Older programs write into a file in the console's code page, which differs from country to country.
fn readable(bytes: Vec<u8>) -> Vec<u8> {
    if std::str::from_utf8(&bytes).is_ok() {
        return bytes;
    }
    let mut wide = vec![0u16; bytes.len()];
    let count = unsafe { MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), &bytes, Some(&mut wide)) };
    String::from_utf16_lossy(&wide[..count as usize]).into_bytes()
}

fn failed(reason: String) -> Outcome {
    Outcome::new(Termination::LaunchFailed(reason))
}

fn prepare(run: &Run, home: &str) -> Result<Start, Outcome> {
    let folder = folder(run.folder.as_deref(), home).map_err(failed)?;
    // Lets a profile skip its slow parts when it is us who start it.
    let mut environment = vec![(brand::SCHEME.to_uppercase(), "1".to_owned())];
    if std::env::var_os("PYTHONIOENCODING").is_none() {
        environment.push(("PYTHONIOENCODING".into(), "utf-8".into()));
    }
    let mut script = None;
    let words = match &run.launch {
        Launch::PowerShell { text, values, loads_profile } => {
            let long = |t: &String| t.encode_utf16().count() > MAX_TEXT;
            if long(text) || values.iter().any(long) {
                return Err(failed(tr!("The command is too long. Keep it in a script file and run that instead.")));
            }
            environment.push((TEXT_VARIABLE.into(), text.clone()));
            environment.push((COUNT_VARIABLE.into(), values.len().to_string()));
            let numbered = values.iter().enumerate();
            environment.extend(numbered.map(|(i, v)| (format!("{VALUE_VARIABLE}{}", i + 1), v.replace('\0', ""))));
            let mut words = vec![powershell(), "-NoLogo".into(), "-NonInteractive".into()];
            if !loads_profile {
                words.push("-NoProfile".into());
            }
            words.extend(["-ExecutionPolicy", "Bypass", "-OutputFormat", "Text", "-Command", BOOTSTRAP].map(Into::into));
            words
        }
        Launch::Program { program, arguments, values, script: text } => {
            let not_found = || Outcome {
                errors: Some(format!("bad interpreter: {program}")),
                ..Outcome::new(Termination::Exited(NOT_FOUND))
            };
            let found = find(program).ok_or_else(not_found)?;
            let name = found.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            // This one reads its values again as commands, and no quoting stops it.
            if name == "cmd" && values.iter().any(|v| v.contains(['&', '|', '<', '>', '^', '%', '"', '\n', '\r'])) {
                return Err(failed(tr!("The Command Prompt would run parts of that value as a command.")));
            }
            let mut words = vec![found.to_string_lossy().into_owned()];
            words.extend(arguments.iter().cloned());
            if let Some(text) = text {
                let is_powershell = name == "powershell" || name == "pwsh";
                let file = Temporary::new(if is_powershell { ".ps1" } else if name == "cmd" { ".cmd" } else { "" });
                // Windows' PowerShell takes a file for its old code page unless this mark leads it.
                let mark = if is_powershell { "\u{feff}" } else { "" };
                if std::fs::write(&file.0, format!("{mark}{text}")).is_err() {
                    return Err(failed(tr!("The script could not be written.")));
                }
                if is_powershell {
                    words.extend(["-ExecutionPolicy", "Bypass", "-File"].map(Into::into));
                }
                words.push(file.0.to_string_lossy().into_owned());
                script = Some(file);
            }
            words.extend(values.iter().cloned());
            words
        }
    };
    Ok(Start { words, environment, folder, script })
}

/// The one every Windows has, so a command means the same on each.
fn powershell() -> String {
    let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    format!("{windows}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe")
}
/// A program by its path or its name. Only real programs: a batch file would read its values as code.
fn find(program: &str) -> Option<PathBuf> {
    let is_program = |p: &PathBuf| {
        p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("com"))
    };
    let path = Path::new(program);
    if path.is_absolute() {
        return Some(path.to_path_buf()).filter(is_program).or_else(|| Some(PathBuf::from(format!("{program}.exe"))).filter(is_program));
    }
    // `/bin/bash` is nowhere on Windows, but `bash` may well be.
    let name = program.rsplit(['/', '\\']).next().filter(|n| !n.is_empty())?;
    let is_shell = ["sh", "bash", "zsh"].contains(&name);
    let git = ["ProgramFiles", "LocalAppData"].iter().filter_map(std::env::var_os).flat_map(|base| {
        let base = PathBuf::from(base);
        [base.join("Git\\bin"), base.join("Programs\\Git\\bin")]
    });
    let system = std::env::var("SystemRoot").unwrap_or_default().to_lowercase();
    let listed = std::env::var_os("PATH").unwrap_or_default();
    let listed = std::env::split_paths(&listed).filter(|dir| {
        // Windows' own `bash` is Linux, where our paths lead nowhere.
        let dir = dir.to_string_lossy().to_lowercase();
        !is_shell || !(dir.starts_with(&system) || dir.contains("\\windowsapps"))
    });
    let folders = listed.chain(git.filter(|_| is_shell));
    folders.flat_map(|dir| [dir.join(name), dir.join(format!("{name}.exe"))]).find(is_program)
}

pub fn run(run: &Run, home: &str) -> Outcome {
    let start = match prepare(run, home) {
        Ok(start) => start,
        Err(outcome) => return outcome,
    };
    // Files, for a pipe would stay open as long as anything the command leaves running.
    let (output, errors) = (Temporary::new(".out"), Temporary::new(".err"));
    let into = |t: &Temporary| File::create(&t.0).map_or(Stdio::null(), Stdio::from);
    let made = Command::new(&start.words[0])
        .args(&start.words[1..])
        .envs(start.environment.iter().cloned())
        .current_dir(&start.folder)
        // Whatever asks for an answer reads the end of it and moves on.
        .stdin(Stdio::null())
        .stdout(into(&output))
        .stderr(into(&errors))
        .creation_flags(CREATE_NO_WINDOW.0)
        .status();
    match made {
        Err(e) => failed(e.to_string()),
        Ok(status) => Outcome {
            termination: Termination::Exited(status.code().unwrap_or(1)),
            output: output.tail(MAX_OUTPUT),
            errors: errors.tail(MAX_ERRORS),
        },
    }
}

pub fn stream(run: &Run, home: &str, stop: &Stop, printed: &mut dyn FnMut(String)) -> Outcome {
    let start = match prepare(run, home) {
        Ok(start) => start,
        Err(outcome) => {
            if let Some(errors) = &outcome.errors {
                printed(format!("{errors}\n"));
            }
            return outcome;
        }
    };
    let console = match Console::start(&start.words, &start.environment, &start.folder) {
        Ok(console) => console,
        Err(e) => return failed(e.message()),
    };
    let stopper = console.stopper();
    stop.on_set(move || stopper.stop());
    let mut decoder = Decoder::default();
    let mut screen = Screen::new(console.width(), console.height());
    let mut told = Instant::now();
    let mut tell = |text: Option<String>, told: &mut Instant| {
        let text = text.map(|t| screen.feed(&t)).filter(|t| !t.is_empty());
        if let Some(text) = text {
            printed(text);
            *told = Instant::now();
        }
    };
    loop {
        // A question never ends its line, so only silence can show it.
        match console.read(decoder.can_flush().then_some(FLUSH)) {
            Ok(bytes) => {
                decoder.append(&bytes);
                let due = told.elapsed() >= FLUSH;
                tell(decoder.take(due), &mut told);
            }
            Err(Ended::Quiet) => tell(decoder.take(true), &mut told),
            Err(Ended::Closed) => break,
        }
    }
    tell(decoder.take(true), &mut told);
    tell(decoder.rest(), &mut told);
    let status = console.status();
    drop(start.script);
    Outcome::new(if stop.is_set() { Termination::Stopped } else { Termination::Exited(status) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(text: &str, values: &[&str]) -> Run {
        let values: Vec<String> = values.iter().map(|v| v.to_string()).collect();
        Run { launch: launch(text, &values, false), folder: None }
    }
    fn home() -> String {
        std::env::var("USERPROFILE").unwrap()
    }
    fn quiet(text: &str, values: &[&str]) -> Outcome {
        run(&shell(text, values), &home())
    }
    fn shown(run: &Run) -> (String, Outcome) {
        let mut log = String::new();
        let outcome = stream(run, &home(), &Stop::default(), &mut |t| log += &t);
        (plain(&log), outcome)
    }
    /// Without colours, as it stands on the page.
    fn plain(log: &str) -> String {
        let (mut out, mut hidden) = (String::new(), false);
        for c in log.chars() {
            match c {
                '\x1b' => hidden = true,
                _ if hidden => hidden = c != 'm',
                '\r' => out.truncate(out.rfind('\n').map_or(0, |i| i + 1)),
                c => out.push(c),
            }
        }
        out.trim().into()
    }
    /// Shell syntax that would leave a file behind if anything ran it.
    fn injection(folder: &Path) -> (String, PathBuf) {
        let marker = folder.join("should-not-exist");
        (format!("\"; New-Item '{}' #$(1) `n", marker.display()), marker)
    }
    fn exited(o: &Outcome) -> i32 {
        match o.termination {
            Termination::Exited(n) => n,
            ref other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_end_of_a_long_output_is_read_without_the_rest() {
        let file = Temporary::new(".txt");
        std::fs::write(&file.0, "é".repeat(50_000) + "end").unwrap();
        for limit in [10, 11] {
            let end = file.tail(limit).unwrap();
            assert!(end.ends_with("ééend") && end.len() <= limit + 3 && !end.contains('\u{FFFD}'), "{end}");
        }
    }
    #[test]
    fn a_silent_run_tells_how_it_went() {
        assert!(quiet("Get-Date | Out-Null", &[]).succeeded());
        assert_eq!(quiet("$PWD.Path", &[]).output.unwrap().to_lowercase(), home().to_lowercase());
        assert_eq!(quiet("$env:AJAR", &[]).output.as_deref(), Some("1"));
        let o = quiet("[Console]::Error.WriteLine('expected failure'); exit 7", &[]);
        assert_eq!((exited(&o), o.errors.as_deref()), (7, Some("expected failure")));
        assert_eq!(quiet("'first'; 'all done'", &[]).last_line().as_deref(), Some("all done"));
        assert_eq!(exited(&quiet("cmd /c exit 3", &[])), 3);
        assert_eq!(exited(&quiet("throw 'no'", &[])), 1);
        assert_eq!(exited(&quiet("if (", &[])), 1);
        assert_eq!(quiet("'héllo wörld — ünï'", &[]).output.as_deref(), Some("héllo wörld — ünï"));
        let unknown = quiet("ajar_probe", &[]);
        assert_eq!(exited(&unknown), NOT_FOUND);
        assert!(unknown.errors.unwrap().contains("ajar_probe"));
    }
    #[test]
    fn values_are_data() {
        let dir = tempfile::tempdir().unwrap();
        let (value, marker) = injection(dir.path());
        let o = quiet("\"$1|$2|$($args.Count)\"", &[&value, ""]);
        assert_eq!(o.output, Some(format!("{value}||2")));
        assert_eq!(quiet("if ($env:__COMMAND_TEXT) { 'left' } else { 'gone' }", &["x"]).output.as_deref(), Some("gone"));
        // A script file of PowerShell's own gets them too.
        let file = dir.path().join("it's a.ps1");
        std::fs::write(&file, "\"<$($args[0])>\"").unwrap();
        let call = format!("& '{}' @args", file.display().to_string().replace('\'', "''"));
        assert_eq!(quiet(&call, &[&value]).output, Some(format!("<{value}>")));
        assert!(!marker.exists());
    }
    #[test]
    fn a_shebang_line_picks_another_program() {
        let dir = tempfile::tempdir().unwrap();
        let (value, marker) = injection(dir.path());
        let o = quiet("#!/bin/bash\na=(x y)\nprintf '%s|%s|%s' \"${a[1]}\" \"$1\" \"$0\"", &[&value]);
        let output = o.output.unwrap();
        let parts: Vec<&str> = output.split('|').collect();
        assert_eq!(parts[..2], ["y", &value]);
        assert!(!Path::new(parts[2]).exists(), "its file goes with it");
        assert!(!marker.exists());
        let missing = quiet("#!/nope/shell-x\ntrue", &[]);
        assert_eq!(exited(&missing), NOT_FOUND);
        assert!(missing.errors.unwrap().contains("/nope/shell-x"));
        assert_eq!(quiet("#!powershell\n\"é $($args[0])\"", &["b c"]).output.as_deref(), Some("é b c"));
        let refused = quiet("#!cmd /c\n@echo %1", &["a & calc"]);
        assert!(matches!(refused.termination, Termination::LaunchFailed(_)));
        // As an imported script starts, straight away and with its values whole.
        let file = dir.path().join("echo me.sh");
        std::fs::write(&file, "printf '%s' \"$1\"").unwrap();
        assert_eq!(quiet(&format!("& 'bash' '{}' @args", file.display()), &[&value]).output, Some(value));
    }
    #[test]
    fn a_folder_that_has_gone_stops_it() {
        let gone = Run { folder: Some("C:\\nope\\not there".into()), ..shell("$PWD.Path", &[]) };
        assert!(matches!(run(&gone, &home()).termination, Termination::LaunchFailed(r) if r.contains("no longer exists")));
        let named = Run { folder: Some("C:\\Windows".into()), ..shell("$PWD.Path", &[]) };
        assert_eq!(run(&named, &home()).output.as_deref(), Some("C:\\Windows"));
        assert_eq!(shown(&named).0, "C:\\Windows");
    }

    #[test]
    fn a_shown_run_keeps_the_order_and_the_status() {
        let (log, o) = shown(&shell("'one'; [Console]::Error.WriteLine('two'); 'three'; cmd /c echo four; exit 7", &[]));
        assert_eq!(log, "one\ntwo\nthree\nfour");
        assert_eq!(exited(&o), 7);
        let (log, o) = shown(&shell("\"[$1]   é —  end\"", &["a b"]));
        assert_eq!(log, "[a b]   é —  end");
        assert!(o.succeeded());
        assert_eq!(shown(&shell("#!/bin/bash\nprintf 'from %s' \"$1\"", &["bash"])).0, "from bash");
    }
    #[test]
    fn output_arrives_while_it_runs_even_without_a_line_end() {
        let dir = tempfile::tempdir().unwrap();
        let gate = dir.path().join("gate");
        let wait = format!("while (!(Test-Path '{}')) {{ Start-Sleep -Milliseconds 20 }}", gate.display());
        let mut log = String::new();
        let o = stream(&shell(&format!("Write-Host -NoNewline 'Continue? [y/N] '; {wait}; 'second'"), &[]), &home(), &Stop::default(), &mut |t| {
            log += &t;
            if log.contains("Continue?") && !gate.exists() {
                assert!(!log.contains("second"));
                std::fs::write(&gate, "").unwrap();
            }
        });
        assert!(o.succeeded());
        assert_eq!(plain(&log), "Continue? [y/N] second");
    }
    #[test]
    fn a_question_gets_no_answer_and_does_not_wait_for_one() {
        let start = Instant::now();
        let (log, _) = shown(&shell("cmd /c 'set /p x=Name? '; 'after'", &[]));
        assert!(log.contains("Name?") && log.ends_with("after"), "{log}");
        assert!(start.elapsed() < Duration::from_secs(20));
    }
    #[test]
    fn large_output_arrives_complete() {
        let (log, _) = shown(&shell("'x' * 20000; 1..3000 | % { \"line $_\" }", &[]));
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!((lines.len(), lines[0].len()), (3001, 20000));
        assert!((1..=3000).all(|n| lines[n] == format!("line {n}")), "{:?}", &lines[1..5]);
    }
    #[test]
    fn a_long_line_after_many_others_stays_one() {
        // What the console really sends when a line goes past the last row, for the day this fails.
        let text = "1..70 | % { \"line $_\" }; 'y' * 300; 'z' * 120; 'end'";
        let start = prepare(&shell(text, &[]), &home()).ok().unwrap();
        let console = Console::start(&start.words, &start.environment, &start.folder).unwrap();
        let mut raw = vec![];
        while let Ok(bytes) = console.read(None) {
            raw.extend(bytes);
        }
        let raw = String::from_utf8_lossy(&raw).into_owned();
        println!("{:?}", &raw[raw.find("line 58").unwrap_or(0)..]);
        let (log, _) = shown(&shell(text, &[]));
        let lines: Vec<usize> = log.lines().skip(70).map(str::len).collect();
        assert_eq!(lines, [300, 120, 3]);
    }
    #[test]
    fn colours_reach_the_window() {
        let mut log = String::new();
        stream(&shell("Write-Host -ForegroundColor Red 'red'", &[]), &home(), &Stop::default(), &mut |t| log += &t);
        assert!(log.contains("\x1b[91mred") || log.contains("\x1b[31mred") || log.contains(";91mred") || log.contains("\x1b[38;5;9mred"), "{log:?}");
    }
    #[test]
    fn stopping_ends_everything_it_started() {
        let stop = std::sync::Arc::new(Stop::default());
        let text = "$p = Start-Process -NoNewWindow -PassThru ping '-n 60 127.0.0.1'; \"pid $($p.Id).\"; Start-Sleep 60";
        let (mut log, mut at) = (String::new(), None);
        let o = stream(&shell(text, &[]), &home(), &stop, &mut |t| {
            log += &t;
            if at.is_none() && plain(&log).contains('.') {
                at = Some(Instant::now());
                stop.set();
            }
        });
        assert_eq!(o.termination, Termination::Stopped);
        assert!(at.unwrap().elapsed() < Duration::from_secs(4), "{:?}", at.unwrap().elapsed());
        let log = plain(&log);
        let pid = log.split("pid ").nth(1).unwrap().split('.').next().unwrap().to_owned();
        let listed = quiet(&format!("(Get-Process -Id {pid} -ErrorAction SilentlyContinue).Count"), &[]);
        assert_eq!(listed.output.as_deref(), Some("0"));
    }
}
