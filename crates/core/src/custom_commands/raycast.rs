//! Raycast's script commands, one custom command for each file that is one.

use super::{Argument, CustomCommand, MAX_ARGUMENTS};
use crate::files::{abbreviate, is_windows, native};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

/// Everything that matters stands at the top, and a script's body can run to megabytes.
const HEAD: u64 = 8 * 1024;
const COMMENTS: [&str; 3] = ["#", "//", "--"];

/// The folder's own files, as Raycast reads its script folders: nothing hidden, nothing deeper.
pub fn scan(folder: &Path, home: &str) -> Vec<CustomCommand> {
    let mut files: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort_by_key(|p| p.file_name().map(|n| n.to_owned()));
    let is_hidden = |p: &Path| p.file_name().is_none_or(|n| n.to_string_lossy().starts_with('.'));
    // Asks about a link's target, as script folders are often full of links.
    let scripts = files.into_iter().filter(|p| !is_hidden(p) && p.is_file());
    scripts.filter_map(|p| command_at(&p.to_string_lossy(), &head(&p)?, home)).collect()
}
fn head(path: &Path) -> Option<String> {
    let mut bytes = vec![];
    std::fs::File::open(path).ok()?.take(HEAD).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 == HEAD {
        // At a line's end, where no character is cut in two.
        bytes.truncate(bytes.iter().rposition(|b| *b == b'\n').unwrap_or(bytes.len()));
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// A file is a script command when it says what runs it and has a title.
pub fn command_at(path: &str, source: &str, home: &str) -> Option<CustomCommand> {
    let directives = directives(source);
    let title = directives.get("title")?;
    let on = |key: &str| directives.get(key).is_some_and(|v| v == "true");
    let mode = directives.get("mode").map(String::as_str);
    let own = path.rsplit_once(['/', '\\']).map_or(path, |p| p.0);
    let folder = directives.get("currentDirectoryPath").map_or(own, String::as_str);
    Some(CustomCommand {
        requires_confirmation: on("needsConfirmation"),
        arguments: arguments(&directives),
        shows_output: matches!(mode, Some("compact" | "fullOutput")),
        folder: Some(short(folder, home)),
        ..CustomCommand::new(title, &call(path, source)?)
    })
}

/// With `~` for the home folder, in the separators the path came with.
pub fn short(path: &str, home: &str) -> String {
    if is_windows(path) {
        native(&abbreviate(&path.replace('\\', "/"), &home.replace('\\', "/"))).replace("~/", "~\\")
    } else {
        abbreviate(path, home)
    }
}

/// The line that runs the file. It ends in the values, or the script would see none.
fn call(path: &str, source: &str) -> Option<String> {
    let line = source.lines().next().and_then(|l| l.strip_prefix("#!")).map(str::trim).filter(|l| !l.is_empty());
    if !is_windows(path) {
        return Some(format!("{} '{}' \"$@\"", line?, path.replace('\'', "'\\''")));
    }
    // PowerShell runs its own scripts, which on Windows carry no `#!` line.
    let mut words = vec![];
    if !path.to_lowercase().ends_with(".ps1") {
        let (program, arguments) = super::shell::interpreter(source)?;
        // `/bin/bash` is nowhere on Windows; `bash` may well be.
        let program = if program.starts_with('/') { program.rsplit('/').next()?.to_owned() } else { program };
        words = std::iter::once(program).chain(arguments).collect();
    }
    words.push(path.to_owned());
    let quoted: Vec<String> = words.iter().map(|w| format!("'{}'", w.replace('\'', "''"))).collect();
    Some(format!("& {} @args", quoted.join(" ")))
}
/// The words of a line as `call` writes it. Such a line only starts a program, so no shell has to.
pub fn script_call(text: &str) -> Option<Vec<String>> {
    let mut rest = text.trim().strip_prefix("& ")?.strip_suffix(" @args")?;
    let mut words = vec![];
    loop {
        rest = rest.strip_prefix('\'')?;
        let mut word = String::new();
        loop {
            let (part, after) = rest.split_once('\'')?;
            word += part;
            rest = after;
            match rest.strip_prefix('\'') {
                Some(more) => {
                    word.push('\'');
                    rest = more;
                }
                None => break,
            }
        }
        words.push(word);
        if rest.is_empty() {
            return Some(words);
        }
        rest = rest.strip_prefix(' ')?;
    }
}

/// The block ends where the code starts; past that, `@raycast.` is the script's own text.
fn directives(source: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in source.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Some(body) = COMMENTS.iter().find_map(|c| line.strip_prefix(c)) else { break };
        let field = body.trim().strip_prefix("@raycast.").and_then(|f| f.split_once(char::is_whitespace));
        if let Some((key, value)) = field.filter(|f| !f.0.is_empty() && !f.1.trim().is_empty()) {
            out.insert(key.into(), value.trim().into());
        }
    }
    out
}
/// Each a JSON object, whose placeholder is what we ask with.
fn arguments(directives: &HashMap<String, String>) -> Vec<Argument> {
    let argument = |i: usize| {
        let value: Value = serde_json::from_str(directives.get(&format!("argument{i}"))?).ok()?;
        let name = value["placeholder"].as_str().filter(|n| !n.is_empty())?;
        Some(Argument::new(name, value["optional"] == true))
    };
    (1..=MAX_ARGUMENTS).filter_map(argument).collect()
}
