#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod art;
#[cfg(windows)]
mod backdrop;
#[cfg(windows)]
mod drag;
#[cfg(windows)]
mod drop;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod windows_;

#[cfg(windows)]
fn main() {
    shell::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Ajar runs on Windows 11. For the interface alone, run ajar-dev.");
}
