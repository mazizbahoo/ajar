//! Reading, writing and watching the clipboard.

use ajar_core::tr;
use super::wide;
use crate::{Clip, Copy, Error, Result};
use ajar_core::clipboard::capture::ImageData;
use ajar_core::clipboard::MAX_TEXT;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

/// On everything we write ourselves, so watching never records it again.
const OWN: &str = concat!(ajar_core::brand!(), " Internal");
/// Any of these present says the copy is a secret, or only passing through.
const SECRET: [&str; 2] = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];
/// Present and zero says the same.
const HISTORY: &str = "CanIncludeInClipboardHistory";
/// An app may write a copy in several steps, and reading between two of them would stop it.
const SETTLE_MS: u32 = 60;
/// Rich text past this would never become an entry.
const MAX_RICH: usize = 4 * 1024 * 1024;

/// Set while the clipboard is only borrowed, so nothing that passes through is recorded.
static ON_LOAN: AtomicBool = AtomicBool::new(false);
/// A clipboard larger or slower than this is not taken away from the user.
const MAX_LOAN: usize = 64 * 1024 * 1024;

/// Another app may hold the clipboard for a moment, so it is worth asking again.
fn with_clipboard<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    for _ in 0..25 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            let out = f();
            let _ = unsafe { CloseClipboard() };
            return out;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}
fn format(name: &str) -> u32 {
    let name = wide(name);
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
}
fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// A format's bytes, at most `limit` of them.
fn bytes(format: u32, limit: usize) -> Option<Vec<u8>> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let from = GlobalLock(memory) as *const u8;
        if from.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(from, GlobalSize(memory).min(limit)).to_vec();
        let _ = GlobalUnlock(memory);
        Some(out)
    }
}
fn text() -> Option<String> {
    // One past the longest entry is enough to see that it is too long.
    let raw = bytes(CF_UNICODETEXT.0 as u32, (MAX_TEXT + 1) * 4)?;
    let units: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|u| *u != 0).collect();
    Some(String::from_utf16_lossy(&units).replace("\r\n", "\n"))
}
fn files() -> Vec<String> {
    unsafe {
        let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) else {
            return vec![];
        };
        let drop = HDROP(handle.0);
        (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                String::from_utf16_lossy(&name[..n])
            })
            .collect()
    }
}

pub fn change() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn plain_text() -> Option<String> {
    with_clipboard(text)
}

pub fn read() -> Option<Copy> {
    if ON_LOAN.load(Ordering::SeqCst) {
        return None;
    }
    // Asked without opening it: the app we paste into may be reading our copy this very moment.
    if has(format(OWN)) {
        return None;
    }
    with_clipboard(|| {
        let kept_out = bytes(format(HISTORY), 4).is_some_and(|b| b.iter().all(|b| *b == 0));
        if has(format(OWN)) || kept_out || SECRET.iter().any(|m| has(format(m))) {
            return None;
        }
        let png = format("PNG");
        let mut copy = Copy {
            files: files(),
            text: text(),
            has_image: has(png) || has(CF_DIB.0 as u32) || has(CF_DIBV5.0 as u32),
            ..Default::default()
        };
        if copy.text.as_ref().is_none_or(|t| t.trim().is_empty()) {
            if copy.has_image {
                copy.image = bytes(png, usize::MAX)
                    .filter(|b| b.starts_with(b"\x89PNG"))
                    .map(ImageData::Png)
                    .or_else(|| bytes(CF_DIBV5.0 as u32, usize::MAX).map(ImageData::Dib))
                    .or_else(|| bytes(CF_DIB.0 as u32, usize::MAX).map(ImageData::Dib));
            }
            if copy.image.is_none() {
                copy.rtf = bytes(format("Rich Text Format"), MAX_RICH);
                copy.html =
                    bytes(format("HTML Format"), MAX_RICH).map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').to_owned());
            }
        }
        Some(copy)
    })
}

/// Hands the clipboard a copy of `data`, which it owns once it accepts it.
fn put(format: u32, data: &[u8]) -> Option<()> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)).ok()?;
        let to = GlobalLock(memory) as *mut u8;
        if to.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
        let _ = GlobalUnlock(memory);
        if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        Some(())
    }
}
fn units(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}
/// `CF_HDROP`'s own layout: a header, then names that each end in a zero, then one more.
pub fn drop_list(paths: &[&str]) -> Vec<u8> {
    let header = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let mut out = unsafe { std::slice::from_raw_parts(&header as *const _ as *const u8, size_of::<DROPFILES>()) }.to_vec();
    paths.iter().for_each(|p| out.extend(units(p)));
    out.extend([0, 0]);
    out
}

pub fn write(clip: &Clip, marked: bool) -> Result<u32> {
    if let Clip::File(path) = clip {
        if !Path::new(path).exists() {
            return Err(Error(tr!("That file has moved or been deleted.")));
        }
    }
    // Windows apps expect their own line breaks.
    let lines = |t: &str| t.replace("\r\n", "\n").replace('\n', "\r\n");
    with_clipboard(|| {
        unsafe { EmptyClipboard() }.ok()?;
        match clip {
            Clip::Text(t) => put(CF_UNICODETEXT.0 as u32, &units(&lines(t)))?,
            Clip::Image { png, dib } => {
                put(format("PNG"), png)?;
                put(CF_DIBV5.0 as u32, dib)?;
            }
            Clip::File(path) => {
                put(CF_HDROP.0 as u32, &drop_list(&[path]))?;
                put(CF_UNICODETEXT.0 as u32, &units(path))?;
            }
            Clip::Html { html, text } => {
                put(CF_UNICODETEXT.0 as u32, &units(&lines(text)))?;
                put(format("HTML Format"), crate::html_format(html).as_bytes())?;
            }
        }
        if marked {
            put(format(OWN), &[1])?;
        }
        Some(())
    })
    .ok_or_else(|| Error(tr!("The clipboard is in use by another app.")))?;
    Ok(change())
}

/// The clipboard, borrowed: what the user had there, until it is given back.
pub struct Loan {
    kept: Vec<(u32, Vec<u8>)>,
    /// The change number when it was taken.
    pub change: u32,
    /// The change number of what stands there instead. However this ends, the user's own comes back.
    lent: Option<u32>,
}
impl Loan {
    /// None when what is there can't be kept, so it had better stay.
    pub fn take() -> Option<Self> {
        let start = Instant::now();
        let kept = with_clipboard(|| {
            let (mut kept, mut size, mut format, mut lost) = (vec![], 0, 0, false);
            loop {
                format = unsafe { EnumClipboardFormats(format) };
                if format == 0 {
                    break;
                }
                // Pictures by handle: Windows makes the plain bitmap from the DIB, and a drawing comes with others.
                let by_handle = [CF_BITMAP, CF_PALETTE, CF_METAFILEPICT, CF_ENHMETAFILE, CF_OWNERDISPLAY];
                if by_handle.iter().any(|f| f.0 as u32 == format) || (0x80..0x90).contains(&format) || (0x300..0x400).contains(&format) {
                    lost = true;
                    continue;
                }
                let Some(data) = bytes(format, usize::MAX) else {
                    lost = true;
                    continue;
                };
                size += data.len();
                kept.push((format, data));
                if size > MAX_LOAN || start.elapsed() > Duration::from_millis(700) {
                    return None;
                }
            }
            (!lost || !kept.is_empty()).then_some(kept)
        })?;
        ON_LOAN.store(true, Ordering::SeqCst);
        Some(Self { kept, change: change(), lent: None })
    }
    /// Puts `text` there, marked so that no clipboard history keeps it.
    pub fn lend(mut self, text: &str) -> Option<Self> {
        let lines = text.replace("\r\n", "\n").replace('\n', "\r\n");
        let mut is_empty = false;
        let done = with_clipboard(|| {
            unsafe { EmptyClipboard() }.ok()?;
            is_empty = true;
            put(CF_UNICODETEXT.0 as u32, &units(&lines))?;
            passing()
        });
        self.lent = is_empty.then(change);
        done.map(|()| self)
    }
    /// Puts everything back, unless somebody copied something since `last`.
    pub fn give_back(mut self, last: u32) {
        self.lent = Some(last);
    }
    fn restore(&self, last: u32) {
        with_clipboard(|| {
            if change() != last {
                return None;
            }
            unsafe { EmptyClipboard() }.ok()?;
            for (format, data) in &self.kept {
                put(*format, data);
            }
            if !self.kept.is_empty() {
                passing();
            }
            Some(())
        });
    }
}
impl Drop for Loan {
    fn drop(&mut self) {
        if let Some(last) = self.lent.take() {
            self.restore(last);
        }
        ON_LOAN.store(false, Ordering::SeqCst);
    }
}
/// Marks what is on the clipboard as nothing new, for us and for Windows' own history and its cloud.
fn passing() -> Option<()> {
    put(format(OWN), &[1])?;
    put(format(HISTORY), &[0; 4])?;
    put(format("CanUploadToCloudClipboard"), &[0; 4])
}

/// A window nobody sees, on a thread of its own, that Windows tells about every change.
pub struct Watch(u32);
impl Watch {
    pub fn start(changed: Box<dyn Fn() + Send>) -> Self {
        let (ready, started) = channel();
        std::thread::spawn(move || unsafe {
            unsafe extern "system" fn plain(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
                DefWindowProcW(w, m, a, b)
            }
            let class = wide(concat!(ajar_core::brand!(), " clipboard"));
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let info = WNDCLASSW {
                lpfnWndProc: Some(plain),
                hInstance: instance.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&info);
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance.into()),
                None,
            );
            let listening = window.as_ref().is_ok_and(|w| AddClipboardFormatListener(*w).is_ok());
            let _ = ready.send(GetCurrentThreadId());
            if !listening {
                return eprintln!("clipboard: can't be watched");
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if message.message == WM_CLIPBOARDUPDATE {
                    // Set again by every further step, so only the finished copy is read.
                    SetTimer(Some(message.hwnd), 1, SETTLE_MS, None);
                } else if message.message == WM_TIMER {
                    let _ = KillTimer(Some(message.hwnd), 1);
                    changed();
                } else {
                    DispatchMessageW(&message);
                }
            }
            if let Ok(w) = window {
                let _ = RemoveClipboardFormatListener(w);
                let _ = DestroyWindow(w);
            }
        });
        Self(started.recv().unwrap_or_default())
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    // One clipboard for the whole desktop, so its tests take turns.
    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn text_goes_out_and_comes_back() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let n = write(&Clip::Text("ajar ✓\nsecond".into()), false).unwrap();
        assert_eq!(change(), n);
        assert_eq!(read().unwrap().text.as_deref(), Some("ajar ✓\nsecond"));
    }
    #[test]
    fn our_own_and_secret_copies_are_not_read() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        write(&Clip::Text("mine".into()), true).unwrap();
        assert_eq!(read(), None);
        for (mark, value) in [(SECRET[0], 1), (SECRET[1], 1), (HISTORY, 0)] {
            with_clipboard(|| {
                unsafe { EmptyClipboard() }.ok()?;
                put(CF_UNICODETEXT.0 as u32, &units("hunter2"))?;
                put(format(mark), &[value, 0, 0, 0])
            })
            .unwrap();
            assert_eq!(read(), None, "{mark}");
        }
        with_clipboard(|| {
            unsafe { EmptyClipboard() }.ok()?;
            put(CF_UNICODETEXT.0 as u32, &units("plain"))?;
            put(format(HISTORY), &[1, 0, 0, 0])
        })
        .unwrap();
        assert_eq!(read().unwrap().text.as_deref(), Some("plain"));
    }
    #[test]
    fn a_file_goes_out_as_itself_and_as_its_path() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let path = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        write(&Clip::File(path.clone()), false).unwrap();
        let copy = read().unwrap();
        assert_eq!(copy.files, [path.clone()]);
        assert_eq!(copy.text, Some(path));
        assert!(write(&Clip::File("C:\\nothing\\here".into()), false).is_err());
        assert_eq!(read().unwrap().files.len(), 1, "a missing file leaves the clipboard alone");
    }
    #[test]
    fn a_loan_is_given_back_whole_and_leaves_no_trace() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let rich = format("Rich Text Format");
        with_clipboard(|| {
            unsafe { EmptyClipboard() }.ok()?;
            put(CF_UNICODETEXT.0 as u32, &units("theirs"))?;
            put(rich, b"{\\rtf1 theirs}")
        })
        .unwrap();
        let loan = Loan::take().unwrap().lend("ours\ntoo").unwrap();
        let lent = change();
        assert_eq!(plain_text().as_deref(), Some("ours\ntoo"));
        assert_eq!(read(), None);
        loan.give_back(lent);
        assert_eq!(plain_text().as_deref(), Some("theirs"));
        assert!(with_clipboard(|| bytes(rich, 100)).unwrap().starts_with(b"{\\rtf1 theirs}"));
        assert_eq!(read(), None, "it is no new copy");
        // An insertion that stops halfway only drops it.
        drop(Loan::take().unwrap().lend("ours").unwrap());
        assert_eq!(plain_text().as_deref(), Some("theirs"));
        // Somebody else's copy in between stays.
        let loan = Loan::take().unwrap().lend("ours").unwrap();
        let lent = change();
        write(&Clip::Text("newer".into()), false).unwrap();
        loan.give_back(lent);
        assert_eq!(read().unwrap().text.as_deref(), Some("newer"));
    }
    #[test]
    fn a_picture_goes_out_as_a_png() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let png = b"\x89PNG and the rest".to_vec();
        write(&Clip::Image { png: png.clone(), dib: vec![124, 0, 0, 0] }, false).unwrap();
        let copy = read().unwrap();
        assert!(copy.has_image);
        assert_eq!(copy.image, Some(ImageData::Png(png)));
    }
    #[test]
    fn changes_are_heard_until_the_watch_ends() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let heard = Arc::new(Mutex::new(0));
        let count = heard.clone();
        let watch = Watch::start(Box::new(move || *count.lock().unwrap() += 1));
        for step in ["o", "on", "one"] {
            write(&Clip::Text(step.into()), false).unwrap();
        }
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(20));
            if *heard.lock().unwrap() > 0 {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(*heard.lock().unwrap(), 1, "steps of one copy are one change");
        drop(watch);
        std::thread::sleep(Duration::from_millis(100));
        let before = *heard.lock().unwrap();
        write(&Clip::Text("two".into()), false).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(*heard.lock().unwrap(), before);
    }
}
