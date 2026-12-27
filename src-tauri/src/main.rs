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
    shell::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Ajar runs on Windows 11. For the interface alone, run ajar-dev.");
}
