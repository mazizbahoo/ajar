//! Global shortcuts. Windows holds the ones with a key; a modifier alone it can only be watched for, and the hook
//! for that is there no longer than something is bound to one.

use super::input::{self, TAG};
use crate::{HotKeyCenter, HotKeyEvent, HotKeyWatcher};
use ajar_core::hotkeys::{HotKeyBinding, HyperEngine, HyperKey, HyperSetup, KeyShortcut, ModifierKey, Modifiers, QuickPressEffect, MAX_GAP};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

enum Order {
    Hold(BTreeMap<String, KeyShortcut>, Sender<BTreeSet<String>>),
    IsFree(KeyShortcut, Sender<bool>),
    Listen(BTreeSet<HotKeyBinding>),
    Hyper(Option<HyperSetup>, Sender<bool>),
    /// What Windows does to a hook that took too long.
    #[cfg(test)]
    LoseHook,
}
pub struct Center {
    thread: u32,
    orders: Sender<Order>,
}
impl Center {
    pub fn start(heard: HotKeyWatcher) -> Self {
        let (out, events) = channel::<HotKeyEvent>();
        // Apart from the thread that holds the keys, so what a shortcut does may ask for other shortcuts.
        std::thread::spawn(move || events.into_iter().for_each(|e| heard(e)));
        let (orders, queue) = channel();
        let (ready, started) = channel();
        std::thread::spawn(move || {
            let mut message = MSG::default();
            // Makes the queue, so an order sent right away is not lost.
            let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
            let _ = ready.send(unsafe { GetCurrentThreadId() });
            serve(queue, out);
        });
        Self { thread: started.recv().unwrap_or_default(), orders }
    }
    fn order(&self, order: Order) {
        let _ = self.orders.send(order);
        let _ = unsafe { PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0)) };
    }
}
impl Drop for Center {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}
impl HotKeyCenter for Center {
    fn hold(&self, all: &BTreeMap<String, KeyShortcut>) -> BTreeSet<String> {
        let (answer, refused) = channel();
        self.order(Order::Hold(all.clone(), answer));
        refused.recv().unwrap_or_default()
    }
    fn is_free(&self, shortcut: KeyShortcut) -> bool {
        let (answer, free) = channel();
        self.order(Order::IsFree(shortcut, answer));
        free.recv().unwrap_or(false)
    }
    fn listen(&self, taps: BTreeSet<HotKeyBinding>) {
        self.order(Order::Listen(taps));
    }
    fn hyper(&self, setup: Option<HyperSetup>) -> bool {
        let (answer, works) = channel();
        self.order(Order::Hyper(setup, answer));
        works.recv().unwrap_or(false)
    }
}

fn register(number: i32, s: KeyShortcut) -> bool {
    let bits = [
        (Modifiers::CTRL, MOD_CONTROL),
        (Modifiers::ALT, MOD_ALT),
        (Modifiers::SHIFT, MOD_SHIFT),
        (Modifiers::WIN, MOD_WIN),
    ];
    let with = |all, (m, bit): &(Modifiers, HOT_KEY_MODIFIERS)| if s.modifiers.has(*m) { all | *bit } else { all };
    unsafe { RegisterHotKey(None, number, bits.iter().fold(MOD_NOREPEAT, with), s.key as u32) }.is_ok()
}

fn serve(orders: Receiver<Order>, out: Sender<HotKeyEvent>) {
    // Every key of every app waits for the hook, also while a slow PC is busy with something else.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
    let mut held: HashMap<i32, (String, KeyShortcut)> = HashMap::new();
    let mut next = 1;
    let mut listening = None;
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        if message.message == WM_HOTKEY {
            if let Some((id, _)) = held.get(&(message.wParam.0 as i32)) {
                let _ = out.send(HotKeyEvent::Pressed(id.clone()));
            }
            continue;
        }
        if message.message == WM_TIMER && message.hwnd.is_invalid() {
            let _ = unsafe { KillTimer(None, message.wParam.0) };
            if !OWED.with(|o| o.borrow().is_empty()) {
                interrupt_hyper();
            } else if HYPER.with(|h| h.borrow().as_ref().is_some_and(HyperEngine::is_active)) {
                if is_heard() {
                    watch_hyper();
                } else {
                    eprintln!("shortcuts: Windows took the key hook away while the Hyper Key was held");
                    interrupt_hyper();
                    listening.iter_mut().for_each(Listening::renew);
                }
            }
            continue;
        }
        if message.message != WM_APP {
            unsafe { DispatchMessageW(&message) };
            continue;
        }
        for order in orders.try_iter() {
            match order {
                Order::Hold(wanted, answer) => {
                    // All that goes first, so a key can move from one action to another.
                    held.retain(|number, (id, s)| {
                        let stays = wanted.get(id) == Some(s);
                        if !stays {
                            let _ = unsafe { UnregisterHotKey(None, *number) };
                        }
                        stays
                    });
                    let mut refused = BTreeSet::new();
                    for (id, s) in wanted {
                        if held.values().any(|h| h.0 == id) {
                            continue;
                        }
                        if register(next, s) {
                            held.insert(next, (id, s));
                            // Windows keeps the numbers from 0xC000 up for libraries.
                            next = next % 0xBFFF + 1;
                        } else {
                            refused.insert(id);
                        }
                    }
                    let _ = answer.send(refused);
                }
                Order::IsFree(s, answer) => {
                    let ours = held.values().any(|h| h.1 == s);
                    let free = ours || register(0, s);
                    if free && !ours {
                        let _ = unsafe { UnregisterHotKey(None, 0) };
                    }
                    let _ = answer.send(free);
                }
                Order::Listen(taps) => {
                    let is_heard = !taps.is_empty();
                    TAPS.with(|t| *t.borrow_mut() = is_heard.then(|| Taps::new(taps, out.clone())));
                    listen(&mut listening);
                }
                Order::Hyper(setup, answer) => {
                    interrupt_hyper();
                    HYPER.with(|h| *h.borrow_mut() = setup.map(HyperEngine::new));
                    listen(&mut listening);
                    let works = setup.is_none() || listening.as_ref().is_some_and(|l| l.keys.is_some());
                    if works && setup.is_some_and(|s| s.key == HyperKey::CapsLock) {
                        // Nobody could turn it off any more.
                        set_caps_lock(false);
                    }
                    let _ = answer.send(works);
                }
                #[cfg(test)]
                Order::LoseHook => drop(listening.as_ref().and_then(|l| l.keys).map(|k| unsafe { UnhookWindowsHookEx(k) })),
            }
        }
        if SWITCHED.take() {
            listening.iter_mut().for_each(Listening::renew);
        }
        if INTERRUPTED.take() {
            interrupt_hyper();
            // Windows drops a hook that once took too long, without a word. This is a good time to have a new one.
            drop(listening.take());
            listen(&mut listening);
        }
    }
    interrupt_hyper();
}
/// The hook is there no longer than someone wants to know about keys.
fn listen(listening: &mut Option<Listening>) {
    let is_wanted = TAPS.with(|t| t.borrow().is_some()) || HYPER.with(|h| h.borrow().is_some());
    if !is_wanted {
        *listening = None;
    } else if listening.as_ref().is_none_or(|l| l.keys.is_none()) {
        *listening = Some(Listening::start());
    }
}
fn interrupt_hyper() {
    let releases = HYPER.with(|h| h.borrow_mut().as_mut().map(HyperEngine::reset)).unwrap_or_default();
    OWED.with(|owed| {
        let mut owed = owed.borrow_mut();
        owed.extend(releases);
        if owed.is_empty() || input::hold_chord(&[], &owed.iter().copied().collect::<Vec<_>>()) {
            owed.clear();
        } else {
            // Another desktop still has the keyboard. Its end is told, but not always before we may press keys again.
            unsafe { SetTimer(None, 0, 250, None) };
        }
    });
}
/// A hook that is gone hears of no release, and the chord would stay down for good.
fn watch_hyper() {
    unsafe { SetTimer(None, 0, 100, None) };
}
/// Whether the hook still hears a key that means nothing.
fn is_heard() -> bool {
    HEARD.set(false);
    input::press_nothing();
    HEARD.get()
}
fn set_caps_lock(on: bool) {
    if input::is_caps_lock_on() != on {
        input::press(VK_CAPITAL);
    }
}

/// What the hook knows. It runs on the thread that serves the orders.
struct Taps {
    bound: BTreeSet<HotKeyBinding>,
    held: BTreeSet<ModifierKey>,
    let_go: Option<(ModifierKey, Instant)>,
    /// The key that is down alone and whose menu has to stay shut.
    masked: Option<ModifierKey>,
    out: Sender<HotKeyEvent>,
}
thread_local! {
    static TAPS: RefCell<Option<Taps>> = const { RefCell::new(None) };
    static HYPER: RefCell<Option<HyperEngine>> = const { RefCell::new(None) };
    /// Another desktop had the keyboard, such as the lock screen, and may have taken a release.
    static INTERRUPTED: Cell<bool> = const { Cell::new(false) };
    /// Another window came to the front.
    static SWITCHED: Cell<bool> = const { Cell::new(false) };
    static HEARD: Cell<bool> = const { Cell::new(false) };
    /// Modifiers the Hyper Key holds that could not be let go of yet.
    static OWED: RefCell<BTreeSet<ModifierKey>> = const { RefCell::new(BTreeSet::new()) };
}

struct Listening {
    keys: Option<HHOOK>,
    clicks: HWINEVENTHOOK,
    desktops: HWINEVENTHOOK,
    fronts: HWINEVENTHOOK,
}
impl Listening {
    fn start() -> Self {
        unsafe {
            let keys = Self::hook();
            if keys.is_none() {
                eprintln!("shortcuts: Windows won't tell about keys");
            }
            let click = EVENT_SYSTEM_CAPTURESTART;
            let clicks = SetWinEventHook(click, click, None, Some(clicked), 0, 0, WINEVENT_OUTOFCONTEXT);
            let switch = EVENT_SYSTEM_DESKTOPSWITCH;
            let desktops = SetWinEventHook(switch, switch, None, Some(switched), 0, 0, WINEVENT_OUTOFCONTEXT);
            let front = EVENT_SYSTEM_FOREGROUND;
            let fronts = SetWinEventHook(front, front, None, Some(came_forward), 0, 0, WINEVENT_OUTOFCONTEXT);
            was_clicked();
            Self { keys, clicks, desktops, fronts }
        }
    }
    fn hook() -> Option<HHOOK> {
        unsafe {
            let module = GetModuleHandleW(None).unwrap_or_default();
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(module.into()), 0).ok()
        }
    }
    /// Windows drops a hook that took too long, and nobody can ask whether it did. The new one is there before the old one goes.
    fn renew(&mut self) {
        let Some(new) = Self::hook() else { return };
        if let Some(old) = self.keys.replace(new) {
            let _ = unsafe { UnhookWindowsHookEx(old) };
        }
    }
}
impl Drop for Listening {
    fn drop(&mut self) {
        if let Some(keys) = self.keys.take() {
            let _ = unsafe { UnhookWindowsHookEx(keys) };
        }
        let _ = unsafe { UnhookWinEvent(self.clicks) };
        let _ = unsafe { UnhookWinEvent(self.desktops) };
        let _ = unsafe { UnhookWinEvent(self.fronts) };
    }
}
unsafe extern "system" fn switched(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    INTERRUPTED.set(true);
    // Waiting for a message doesn't end with a call like this one.
    let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0));
}
unsafe extern "system" fn came_forward(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    SWITCHED.set(true);
    let _ = PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0));
}
unsafe extern "system" fn clicked(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    TAPS.with(|t| t.borrow().as_ref().map(|t| t.out.send(HotKeyEvent::OtherInput)));
}
/// Whether a mouse button went down since this was last asked. Watching the mouse would mean waking for every move.
fn was_clicked() -> bool {
    let buttons = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2];
    buttons.iter().fold(false, |any, b| unsafe { GetAsyncKeyState(b.0 as i32) } & 1 != 0 || any)
}

unsafe extern "system" fn hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        HEARD.set(true);
        let k = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        // The Ctrl that Windows itself adds to AltGr was never pressed by anyone.
        let made_up = k.vkCode == VK_LCONTROL.0 as u32 && k.scanCode == 0x21D;
        let is_down = !k.flags.contains(LLKHF_UP);
        if k.dwExtraInfo != TAG && hyper(k.vkCode as u16, is_down, made_up) {
            return LRESULT(1);
        }
        if k.dwExtraInfo != TAG && !made_up {
            let masks = TAPS.with(|t| t.borrow_mut().as_mut().and_then(|t| t.key(k.vkCode as u16, is_down)));
            // Our keys arrive before the one this call is about, so its release is held back and comes after them.
            if masks.is_some_and(input::let_go_unseen) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}
/// Answers whether nobody else may hear of the key.
fn hyper(code: u16, is_down: bool, made_up: bool) -> bool {
    let at = unsafe { GetTickCount64() } as f64 / 1000.0;
    let told = HYPER.with(|h| {
        let mut h = h.borrow_mut();
        let engine = h.as_mut()?;
        let setup = engine.setup();
        if made_up {
            // The other half of an AltGr that is the Hyper Key itself.
            let swallows = setup.key == HyperKey::Modifier(ModifierKey::RightAlt);
            return Some((setup, ajar_core::hotkeys::HyperStep { swallows, ..Default::default() }));
        }
        Some((setup, engine.handle(code, is_down, at)))
    });
    let Some((setup, step)) = told else { return false };
    if !step.presses.is_empty() {
        // To anything that waits for a modifier alone, this is another key.
        TAPS.with(|t| t.borrow().as_ref().map(|t| t.out.send(HotKeyEvent::OtherInput)));
        watch_hyper();
    }
    if !step.presses.is_empty() || !step.releases.is_empty() {
        input::hold_chord(&step.presses, &step.releases);
    }
    match step.unused.and_then(|held| setup.quick_press.effect(held, input::is_caps_lock_on())) {
        Some(QuickPressEffect::Escape) => drop(input::press(VK_ESCAPE)),
        Some(QuickPressEffect::SetCapsLock(on)) => set_caps_lock(on),
        None => {}
    }
    step.swallows
}
impl Taps {
    fn new(bound: BTreeSet<HotKeyBinding>, out: Sender<HotKeyEvent>) -> Self {
        Self { bound, held: BTreeSet::new(), let_go: None, masked: None, out }
    }
    /// Answers with the key when it goes up and the menu it would open on its own has to be kept shut.
    fn key(&mut self, code: u16, is_down: bool) -> Option<ModifierKey> {
        let Some(key) = ModifierKey::from_vk(code) else {
            if is_down {
                self.masked = None;
                let ends = [VK_RETURN.0, VK_ESCAPE.0].contains(&code);
                let _ = self.out.send(if ends { HotKeyEvent::EndKey } else { HotKeyEvent::OtherInput });
            }
            return None;
        };
        let before = self.held.clone();
        // Another desktop may have taken a release, as the lock screen does.
        self.held.retain(|k| *k == key || unsafe { GetAsyncKeyState(k.vk() as i32) } < 0);
        if is_down { self.held.insert(key) } else { self.held.remove(&key) };
        if self.held == before {
            return None;
        }
        if was_clicked() {
            let _ = self.out.send(HotKeyEvent::OtherInput);
        }
        let _ = self.out.send(HotKeyEvent::Modifiers(self.held.clone()));
        if !is_down {
            self.let_go = Some((key, Instant::now()));
            return self.masked.take().filter(|k| *k == key);
        }
        self.masked = self.masks(key).then_some(key);
        None
    }
    /// Win opens Start and Alt the menu bar. A bound tap opens neither; the first half of a double one still does,
    /// for it may be all there is.
    fn masks(&self, key: ModifierKey) -> bool {
        use HotKeyBinding as B;
        let has_menu = !matches!(key.modifier(), ajar_core::hotkeys::Modifier::Control | ajar_core::hotkeys::Modifier::Shift);
        let is_second = self.let_go.is_some_and(|(k, at)| k.modifier() == key.modifier() && at.elapsed().as_secs_f64() <= MAX_GAP);
        let double = self.bound.contains(&B::DoubleModifier(key)) || self.bound.contains(&B::DoubleTap(key.modifier()));
        has_menu && self.held.len() == 1 && (self.bound.contains(&B::Modifier(key)) || is_second && double)
    }
}

/// Each key's own character in the layout in use. Letters and digits go by their key, as Windows' shortcuts do.
pub fn characters() -> BTreeMap<u16, String> {
    let layout = unsafe { GetKeyboardLayout(0) };
    let own = (0x30..=0x39).chain(0x41..=0x5A).map(|k: u16| (k, char::from(k as u8).to_ascii_lowercase()));
    let keypad = (0x60..=0x69).map(|k: u16| (k, char::from(b'0' + (k - 0x60) as u8)));
    let others = (0x6A..=0x6F).chain(0xBA..=0xE2).filter_map(|k: u16| {
        let c = unsafe { MapVirtualKeyExW(k as u32, MAPVK_VK_TO_CHAR, Some(layout)) } & 0x7FFF_FFFF;
        char::from_u32(c).filter(|c| !c.is_control() && !c.is_whitespace()).map(|c| (k, c))
    });
    own.chain(keypad).chain(others).map(|(k, c)| (k, c.to_lowercase().collect())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// There is only one keyboard.
    static KEYBOARD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    use ajar_core::hotkeys::vk;
    use std::time::Duration;

    const TEST: Modifiers = Modifiers::CTRL;
    fn odd(key: u16) -> KeyShortcut {
        KeyShortcut::new(key, TEST | Modifiers::ALT | Modifiers::SHIFT)
    }

    #[test]
    fn a_key_is_held_moved_and_given_back() {
        let _alone = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
        let (out, events) = channel();
        let center = Center::start(std::sync::Arc::new(move |e| drop(out.send(e))));
        let (one, two) = (odd(vk::F1 + 19), odd(vk::F1 + 20));
        assert!(center.is_free(one));
        assert!(center.hold(&BTreeMap::from([("a".into(), one)])).is_empty());
        // Another program would now find it taken, while it stays free to us.
        let other = Center::start(std::sync::Arc::new(|_| {}));
        assert!(!other.is_free(one) && center.is_free(one));
        assert_eq!(other.hold(&BTreeMap::from([("x".into(), one)])), BTreeSet::from(["x".to_owned()]));
        assert!(center.hold(&BTreeMap::from([("a".into(), two), ("b".into(), one)])).is_empty());
        input::press_all(&[VK_CONTROL, VK_MENU, VK_SHIFT, VIRTUAL_KEY(one.key)]);
        match events.recv_timeout(Duration::from_secs(5)) {
            Ok(HotKeyEvent::Pressed(id)) => assert_eq!(id, "b"),
            other => panic!("{other:?}"),
        }
        assert!(center.hold(&BTreeMap::new()).is_empty());
        assert!(other.is_free(one));
    }
    /// The words that would come of the events: which modifiers are down after each.
    #[test]
    fn a_modifier_alone_is_heard_going_down_and_up() {
        let _alone = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
        let (out, events) = channel();
        let center = Center::start(std::sync::Arc::new(move |e| drop(out.send(e))));
        center.listen(BTreeSet::from([HotKeyBinding::DoubleModifier(ModifierKey::RightControl)]));
        // An answer means that the order before it was carried out too.
        center.is_free(odd(vk::F1 + 21));
        input::press_all(&[VK_RCONTROL]);
        input::press_all(&[VK_RCONTROL]);
        let mut heard = vec![];
        while let Ok(e) = events.recv_timeout(Duration::from_secs(1)) {
            // Other tests press keys of their own meanwhile.
            match e {
                HotKeyEvent::Modifiers(held) => heard.push(held.contains(&ModifierKey::RightControl)),
                other => eprintln!("{other:?}"),
            }
        }
        heard.dedup();
        assert_eq!(heard, [true, false, true, false]);
    }
    thread_local! {
        static SEEN: RefCell<Vec<(u16, bool)>> = const { RefCell::new(vec![]) };
    }
    unsafe extern "system" fn witness(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
        let k = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        SEEN.with(|s| s.borrow_mut().push((k.vkCode as u16, !k.flags.contains(LLKHF_UP))));
        unsafe { CallNextHookEx(None, code, message, data) }
    }
    /// What reaches Windows when these are pressed: a hook from before ours hears only what ours lets through.
    fn passed_on(bound: HotKeyBinding, press: impl FnOnce()) -> Vec<(u16, bool)> {
        let module = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
        let before = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(witness), Some(module.into()), 0) }.unwrap();
        let center = Center::start(std::sync::Arc::new(|_| {}));
        center.listen(BTreeSet::from([bound]));
        center.is_free(odd(vk::F1 + 21));
        press();
        let until = Instant::now() + Duration::from_millis(700);
        let mut message = MSG::default();
        while Instant::now() < until {
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {}
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = unsafe { UnhookWindowsHookEx(before) };
        SEEN.with(RefCell::take)
    }
    #[test]
    fn start_never_sees_a_bound_windows_key_alone() {
        let _alone = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
        const NOTHING: u16 = 0xE8;
        let win = VK_LWIN.0;
        let bound = HotKeyBinding::Modifier(ModifierKey::LeftWin);
        let tapped = passed_on(bound, || {
            // Apart, for the hooks answer on this thread and on the other.
            std::thread::spawn(|| {
                input::by_hand(&[(VK_LWIN, false)]);
                std::thread::sleep(Duration::from_millis(40));
                input::by_hand(&[(VK_LWIN, true)]);
            });
        });
        assert_eq!(tapped, [(win, true), (NOTHING, true), (NOTHING, false), (win, false)], "between, or Start opens");
        assert!(unsafe { GetAsyncKeyState(win as i32) } >= 0, "it is up again");
    }
    #[test]
    fn caps_lock_holds_the_chord_and_stops_being_caps_lock() {
        let _alone = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
        use ajar_core::hotkeys::QuickPress;
        let (out, events) = channel();
        let center = Center::start(std::sync::Arc::new(move |e| drop(out.send(e))));
        let chord = KeyShortcut::new(vk::F1 + 18, Modifiers::hyper(true));
        assert!(center.hold(&BTreeMap::from([("h".into(), chord)])).is_empty());
        let setup = |quick_press| Some(HyperSetup { key: HyperKey::CapsLock, includes_shift: true, quick_press });
        assert!(center.hyper(setup(QuickPress::Nothing)));
        let was_on = input::is_caps_lock_on();
        let key = VIRTUAL_KEY(chord.key);
        input::by_hand(&[(VK_CAPITAL, false), (key, false), (key, true), (VK_CAPITAL, true)]);
        let heard = events.recv_timeout(Duration::from_secs(5));
        assert!(matches!(&heard, Ok(HotKeyEvent::Pressed(id)) if id == "h"), "{heard:?}");
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(input::is_caps_lock_on(), was_on);
        let up = |k: i32| unsafe { GetAsyncKeyState(k) } >= 0;
        assert!(up(VK_LWIN.0 as i32) && up(VK_LCONTROL.0 as i32), "the chord is let go of");
        // Off again, the key alone reaches Windows as before.
        assert!(center.hyper(None));
        input::press_all(&[key]);
        assert!(events.recv_timeout(Duration::from_millis(500)).is_err());
        center.hold(&BTreeMap::new());
    }
    #[test]
    fn a_chord_is_let_go_of_when_windows_takes_the_hook_away() {
        let _alone = KEYBOARD.lock().unwrap_or_else(|e| e.into_inner());
        use ajar_core::hotkeys::QuickPress;
        let center = Center::start(std::sync::Arc::new(|_| {}));
        assert!(center.hyper(Some(HyperSetup { key: HyperKey::CapsLock, includes_shift: true, quick_press: QuickPress::Nothing })));
        let is_down = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } < 0;
        input::by_hand(&[(VK_CAPITAL, false)]);
        std::thread::sleep(Duration::from_millis(300));
        assert!(is_down(VK_LWIN) && is_down(VK_LCONTROL), "it is held as long as the key is");
        center.order(Order::LoseHook);
        std::thread::sleep(Duration::from_millis(500));
        let still = [VK_LWIN, VK_LCONTROL, VK_LMENU, VK_LSHIFT].map(is_down);
        // Heard again by the new hook.
        input::by_hand(&[(VK_CAPITAL, true)]);
        input::by_hand(&[(VK_CAPITAL, false)]);
        std::thread::sleep(Duration::from_millis(100));
        let again = is_down(VK_LWIN);
        input::by_hand(&[(VK_CAPITAL, true)]);
        assert_eq!(still, [false; 4]);
        assert!(again);
        assert!(center.hyper(None));
    }
    #[test]
    fn keys_are_called_by_their_layout() {
        let all = characters();
        assert_eq!(all[&(b'K' as u16)], "k");
        assert_eq!(all[&0x31], "1");
        assert!(all.contains_key(&0xBC), "the comma key: {all:?}");
    }
}

/// Waits until the key or one of its modifiers is up. Only asked while a shortcut is held, so nothing runs otherwise.
pub fn wait_for_release(s: KeyShortcut, given_up: &dyn Fn() -> bool) {
    let is_down = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0;
    while is_down(VIRTUAL_KEY(s.key)) && !given_up() {
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
}
