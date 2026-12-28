#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod art;
#[cfg(windows)]
mod backdrop;
#[cfg(windows)]
mod drag;
#[cfg(windows)]
mod drop;
mod framed;
#[cfg(windows)]
mod guides;
#[cfg(windows)]
mod intro;
#[cfg(windows)]
mod notes;
#[cfg(windows)]
mod share;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod windows_;

#[cfg(windows)]
fn main() {
    use ajar_platform::file_index;
    // The helper that lists the disk is this same program, and ends when it has.
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, out, request] = &args[..] {
        if flag == file_index::FLAG {
            std::process::exit(file_index::run_helper(out, request));
        }
    }
    if args.get(1).is_some_and(|flag| flag == ajar_core::ai::servers::RELAY) {
        std::process::exit(relay(&args[2..]));
    }
    if args.get(1).is_some_and(|flag| flag == ajar_platform::windows::secrets::FORGET) {
        // The links only where they open this very copy.
        for scheme in [ajar_core::brand::SCHEME, "raycast", "com.raycast"] {
            let _ = ajar_platform::windows::links::borrow(scheme, "", false);
        }
        return ajar_platform::windows::secrets::forget_all();
    }
    shell::run();
}

/// Starts a server of Codex's under the names it expects its secrets by, and is gone when it is. It speaks to Codex itself.
#[cfg(windows)]
fn relay(words: &[String]) -> i32 {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Some(start) = ajar_core::ai::servers::relayed(words, |name| std::env::var(name).ok()) else { return 2 };
    let mut command = std::process::Command::new(&start.path);
    command.args(&start.arguments).creation_flags(CREATE_NO_WINDOW);
    for name in &start.remove {
        command.env_remove(name);
    }
    command.envs(start.set);
    match command.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(_) => 127,
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Ajar runs on Windows 11. For the interface alone, run ajar-dev.");
}
