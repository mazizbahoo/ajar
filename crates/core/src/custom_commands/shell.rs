//! How a command's text becomes a program to start. Values always travel beside the text, never in it.

use super::raycast;

/// What Windows is asked to start.
#[derive(Debug, Clone, PartialEq)]
pub enum Launch {
    /// PowerShell runs `BOOTSTRAP`, which reads the text and the values from the environment.
    PowerShell { text: String, values: Vec<String>, loads_profile: bool },
    /// A program of its own, with the values after its arguments.
    Program { program: String, arguments: Vec<String>, values: Vec<String>, script: Option<String> },
}

pub fn launch(text: &str, values: &[String], loads_profile: bool) -> Launch {
    let values = values.to_vec();
    if let Some((program, arguments)) = interpreter(text) {
        return Launch::Program { program, arguments, values, script: Some(text.into()) };
    }
    if let Some(mut words) = raycast::script_call(text) {
        let program = words.remove(0);
        // One of PowerShell's own scripts needs PowerShell.
        if !program.to_lowercase().ends_with(".ps1") {
            return Launch::Program { program, arguments: words, values, script: None };
        }
    }
    Launch::PowerShell { text: text.into(), values, loads_profile }
}

/// The program a `#!` line names, and its arguments. `/usr/bin/env` stands for whatever follows it.
pub fn interpreter(text: &str) -> Option<(String, Vec<String>)> {
    let line = text.strip_prefix("#!")?.lines().next()?.trim();
    // A Windows path may hold spaces, and quotes say where it ends.
    let (first, rest) = match line.strip_prefix('"').and_then(|l| l.split_once('"')) {
        Some(quoted) => quoted,
        None => line.split_once(char::is_whitespace).unwrap_or((line, "")),
    };
    let mut words = std::iter::once(first).chain(rest.split_whitespace()).map(str::to_owned);
    let mut program = words.next().filter(|p| !p.is_empty())?;
    if program.ends_with("/env") {
        program = words.find(|w| w != "-S")?;
    }
    Some((program, words.collect()))
}

/// The variables that carry the text and the values in. The bootstrap takes them away again before the text runs.
pub const TEXT_VARIABLE: &str = "__COMMAND_TEXT";
pub const VALUE_VARIABLE: &str = "__COMMAND_VALUE_";
pub const COUNT_VARIABLE: &str = "__COMMAND_VALUES";

/// Gives the text `$1`, `$2` … and `$args`, and ends with its status. PowerShell itself would only say 1 for a
/// failure; a name nobody knows is 127, as every other shell puts it.
pub const BOOTSTRAP: &str = "\
try{$OutputEncoding=[Console]::OutputEncoding=New-Object System.Text.UTF8Encoding $false}catch{};\
$ProgressPreference='SilentlyContinue';\
$__t=$env:__COMMAND_TEXT;$__v=@();\
for($__i=1;$__i -le [int]$env:__COMMAND_VALUES;$__i++){\
$__n='__COMMAND_VALUE_'+$__i;$__v+=[string][Environment]::GetEnvironmentVariable($__n);\
Set-Variable $__i $__v[-1];[Environment]::SetEnvironmentVariable($__n,$null)};\
$env:__COMMAND_TEXT=$null;$env:__COMMAND_VALUES=$null;$Error.Clear();$global:LASTEXITCODE=0;\
$__s=try{[ScriptBlock]::Create($__t+\"`n\"+'if($?){exit 0};\
if($Error.Count -and $Error[0].Exception -is [Management.Automation.CommandNotFoundException]){exit 127};\
if($LASTEXITCODE){exit $LASTEXITCODE};exit 1')}catch{[Console]::Error.WriteLine($_.Exception.InnerException.Message);exit 1};\
. $__s @__v";

/// The status of a program that isn't there.
pub const NOT_FOUND: i32 = 127;

/// How a run ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Termination {
    Exited(i32),
    /// Nothing ever ran, so nothing was printed.
    LaunchFailed(String),
    /// Apart from the status, which says nothing about who ended it.
    Stopped,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub termination: Termination,
    /// The end of what a silent run printed. A shown run reports as it goes.
    pub output: Option<String>,
    pub errors: Option<String>,
}
impl Outcome {
    pub fn new(termination: Termination) -> Self {
        Self { termination, output: None, errors: None }
    }
    pub fn succeeded(&self) -> bool {
        self.termination == Termination::Exited(0)
    }
    pub fn last_line(&self) -> Option<String> {
        self.output.as_ref()?.lines().map(str::trim).rfind(|l| !l.is_empty()).map(str::to_owned)
    }
}

/// The last `limit` bytes as text, starting at a whole character, trimmed.
pub fn tail(bytes: &[u8], limit: usize) -> Option<String> {
    let mut from = bytes.len().saturating_sub(limit);
    while from > 0 && bytes.get(from).is_some_and(|b| b & 0xC0 == 0x80) {
        from += 1;
    }
    let text = String::from_utf8_lossy(&bytes[from..]).trim().to_owned();
    (!text.is_empty()).then_some(text)
}
