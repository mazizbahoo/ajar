//! The keys typed in other apps, for keywords. The hook only passes them on, for Windows and the app both wait
//! for it; what they mean is worked out on another thread, and forgotten there.

use super::caret;
use super::input::TAG;
use crate::Heard;
use ajar_core::snippets::keywords::Key;
use std::cell::{Cell, RefCell};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{NormalizationC, NormalizeString};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How long the answer about one password field may be trusted while the focus stays.
const FRESH: Duration = Duration::from_secs(1);

struct Press {
    code: VIRTUAL_KEY,
    scan: u32,
    is_down: bool,
    is_ours: bool,
    /// Shift, Ctrl, left Alt, right Alt, Win and Caps Lock, as they stood at that moment.
    shift: bool,
    ctrl: bool,
    alt: bool,
    alt_gr: bool,
    win: bool,
    caps: bool,
}
enum Event {
    Press(Press),
    Focus,
    Click,
    Window,
}
thread_local!(static OUT: RefCell<Option<Sender<Event>>> = const { RefCell::new(None) });
fn tell(event: Event) {
    OUT.with(|out| out.borrow().as_ref().map(|out| out.send(event)));
}

unsafe extern "system" fn hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } < 0;
        tell(Event::Press(Press {
            code: VIRTUAL_KEY(k.vkCode as u16),
            scan: k.scanCode,
            is_down: !k.flags.contains(LLKHF_UP),
            is_ours: k.dwExtraInfo == TAG,
            shift: held(VK_SHIFT),
            ctrl: held(VK_CONTROL),
            alt: held(VK_LMENU),
            alt_gr: held(VK_RMENU),
            win: held(VK_LWIN) || held(VK_RWIN),
            caps: unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0,
        }));
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}
unsafe extern "system" fn event(_: HWINEVENTHOOK, event: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    tell(match event {
        EVENT_SYSTEM_FOREGROUND => Event::Window,
        EVENT_SYSTEM_CAPTURESTART => Event::Click,
        _ => Event::Focus,
    });
}

pub struct Watch(u32);
impl Watch {
    pub fn start(heard: Arc<dyn Fn(Heard) + Send + Sync>) -> Self {
        let (out, events) = channel();
        std::thread::spawn(move || listen(events, heard));
        let (ready, started) = channel();
        std::thread::spawn(move || unsafe {
            OUT.with(|o| *o.borrow_mut() = Some(out));
            let module = GetModuleHandleW(None).unwrap_or_default();
            let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(module.into()), 0);
            let watch = |e| SetWinEventHook(e, e, None, Some(event), 0, 0, WINEVENT_OUTOFCONTEXT);
            let watches = [EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_CAPTURESTART, EVENT_OBJECT_FOCUS].map(watch);
            // Makes the queue, so a stop sent right away is not lost.
            let mut message = MSG::default();
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
            if keys.is_err() {
                eprintln!("snippets: Windows won't tell about keys");
            }
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
            if let Ok(keys) = keys {
                let _ = UnhookWindowsHookEx(keys);
            }
            for w in watches {
                let _ = UnhookWinEvent(w);
            }
            OUT.with(|o| *o.borrow_mut() = None);
        });
        Self(started.recv().unwrap_or_default())
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

fn listen(events: Receiver<Event>, heard: Arc<dyn Fn(Heard) + Send + Sync>) {
    let secret: Cell<Option<(Instant, bool)>> = Cell::new(None);
    let mut accent = None;
    for event in events {
        match event {
            Event::Focus => secret.set(None),
            Event::Click => heard(Heard::Click),
            Event::Window => {
                secret.set(None);
                accent = None;
                heard(Heard::Window);
            }
            Event::Press(press) => {
                let window = unsafe { GetForegroundWindow() };
                let mut process = 0;
                let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
                if process == std::process::id() {
                    continue;
                }
                // Asking takes a while, so only what could be text asks.
                let is_secret = || {
                    let known = secret.get().filter(|(at, _)| at.elapsed() < FRESH);
                    known.map(|k| k.1).unwrap_or_else(|| {
                        let now = caret::is_secret();
                        secret.set(Some((Instant::now(), now)));
                        now
                    })
                };
                let layout = unsafe { GetKeyboardLayout(thread) };
                heard(Heard::Key(describe(&press, layout, &mut accent, is_secret)));
            }
        }
    }
}

fn describe(p: &Press, layout: HKL, accent: &mut Option<char>, is_secret: impl Fn() -> bool) -> Key {
    let is_modifier = matches!(
        p.code,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
            | VK_CAPITAL
    );
    // AltGr is Ctrl and the right Alt at once, and types letters.
    let has_command = p.win || (p.ctrl != p.alt_gr && !is_modifier) || (p.alt && !is_modifier);
    let moves_caret = matches!(
        p.code,
        VK_RETURN | VK_ESCAPE | VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_DELETE
    );
    let mut key = Key {
        is_synthetic: p.is_ours,
        is_modifier,
        is_down: p.is_down,
        has_command: has_command && !is_modifier,
        moves_caret,
        is_backspace: p.code == VK_BACK,
        ..Default::default()
    };
    if p.is_ours || is_modifier || !p.is_down {
        return key;
    }
    key.is_secret = is_secret();
    if key.is_secret || key.has_command || moves_caret || key.is_backspace {
        *accent = None;
        return key;
    }
    key.text = Some(typed(p, layout, accent));
    key
}

/// The text a key makes. A key that only waits for the next letter makes none yet.
fn typed(p: &Press, layout: HKL, accent: &mut Option<char>) -> String {
    let made = if p.code == VK_PACKET {
        // Sent as a character by a program such as an on-screen keyboard.
        Made::Text(String::from_utf16_lossy(&[p.scan as u16]))
    } else {
        look_up(p, layout)
    };
    match (made, accent.take()) {
        (Made::Accent(c), None) => {
            *accent = Some(c);
            String::new()
        }
        (Made::Accent(c), Some(before)) => format!("{before}{c}"),
        (Made::Text(t), None) => t,
        (Made::Text(t), Some(before)) => with_accent(before, &t),
    }
}
enum Made {
    Text(String),
    Accent(char),
}
fn look_up(p: &Press, layout: HKL) -> Made {
    let mut state = [0u8; 256];
    for (k, on) in [(VK_SHIFT, p.shift), (VK_CONTROL, p.ctrl), (VK_MENU, p.alt || p.alt_gr)] {
        state[k.0 as usize] = if on { 0x80 } else { 0 };
    }
    state[VK_CAPITAL.0 as usize] = p.caps as u8;
    let mut out = [0u16; 8];
    // 4 leaves the layout's own memory of a waiting accent alone, which belongs to the app being typed in.
    let n = unsafe { ToUnicodeEx(p.code.0 as u32, p.scan, &state, &mut out, 4, Some(layout)) };
    match n {
        ..0 => char::from_u32(out[0] as u32).map_or(Made::Text(String::new()), Made::Accent),
        n => Made::Text(String::from_utf16_lossy(&out[..n as usize])),
    }
}
/// `´` then `e` is `é`; where the two don't join, both are typed.
fn with_accent(accent: char, letter: &str) -> String {
    const JOINING: [(char, char); 13] = [
        ('`', '\u{300}'),
        ('´', '\u{301}'),
        ('\'', '\u{301}'),
        ('^', '\u{302}'),
        ('~', '\u{303}'),
        ('¯', '\u{304}'),
        ('˘', '\u{306}'),
        ('˙', '\u{307}'),
        ('¨', '\u{308}'),
        ('"', '\u{308}'),
        ('°', '\u{30A}'),
        ('ˇ', '\u{30C}'),
        ('¸', '\u{327}'),
    ];
    if letter == " " {
        return accent.into();
    }
    let joined = JOINING.iter().find(|j| j.0 == accent).and_then(|(_, mark)| {
        let apart: Vec<u16> = format!("{letter}{mark}").encode_utf16().collect();
        let mut out = [0u16; 16];
        let n = unsafe { NormalizeString(NormalizationC, &apart, Some(&mut out)) };
        let joined = String::from_utf16_lossy(&out[..n.max(0) as usize]);
        (joined.chars().count() == 1).then_some(joined)
    });
    joined.unwrap_or_else(|| format!("{accent}{letter}"))
}

/// Whether the window composes its text out of keys, as for Chinese, Japanese and Korean: what was typed is then
/// not what stands there.
pub fn composes(window: HWND) -> bool {
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window, None)) };
    matches!(layout.0 as usize & 0x3ff, 0x04 | 0x11 | 0x12)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: u16) -> Press {
        let scan = unsafe { MapVirtualKeyW(code as u32, MAPVK_VK_TO_VSC) };
        Press {
            code: VIRTUAL_KEY(code),
            scan,
            is_down: true,
            is_ours: false,
            shift: false,
            ctrl: false,
            alt: false,
            alt_gr: false,
            win: false,
            caps: false,
        }
    }
    fn layout(name: &str) -> HKL {
        let name = super::super::wide(name);
        unsafe { LoadKeyboardLayoutW(windows::core::PCWSTR(name.as_ptr()), KLF_NOTELLSHELL) }.unwrap()
    }
    fn text(p: &Press, layout: HKL, accent: &mut Option<char>) -> Option<String> {
        describe(p, layout, accent, || false).text
    }

    #[test]
    fn keys_make_the_text_of_their_layout() {
        let us = layout("00000409");
        let mut none = None;
        assert_eq!(text(&press(b'1' as u16), us, &mut none).as_deref(), Some("1"));
        assert_eq!(text(&Press { shift: true, ..press(b'1' as u16) }, us, &mut none).as_deref(), Some("!"));
        assert_eq!(text(&Press { shift: true, ..press(b'S' as u16) }, us, &mut none).as_deref(), Some("S"));
    }
    #[test]
    fn alt_gr_types_and_ctrl_does_not() {
        let german = layout("00000407");
        let mut none = None;
        let q = Press { ctrl: true, alt_gr: true, ..press(b'Q' as u16) };
        assert_eq!(text(&q, german, &mut none).as_deref(), Some("@"));
        let c = describe(&Press { ctrl: true, ..press(b'C' as u16) }, german, &mut none, || false);
        assert!(c.has_command && c.text.is_none());
    }
    #[test]
    fn a_waiting_accent_joins_the_next_letter() {
        let french = layout("0000040c");
        let mut accent = None;
        let hat = Press { scan: 0x1a, ..press(VK_OEM_6.0) };
        assert_eq!(text(&hat, french, &mut accent).as_deref(), Some(""));
        assert_eq!(accent, Some('^'));
        assert_eq!(text(&press(b'E' as u16), french, &mut accent).as_deref(), Some("ê"));
        assert_eq!(accent, None);
        assert_eq!(with_accent('^', "x"), "^x");
        assert_eq!(with_accent('´', " "), "´");
    }
    #[test]
    fn a_password_is_never_looked_at() {
        let key = describe(&press(b'A' as u16), layout("00000409"), &mut None, || true);
        assert!(key.is_secret && key.text.is_none());
    }
    #[test]
    fn our_own_keys_are_told_apart() {
        let ours = Press { is_ours: true, ..press(b'A' as u16) };
        assert!(describe(&ours, layout("00000409"), &mut None, || panic!("no need to ask")).is_synthetic);
    }
}
