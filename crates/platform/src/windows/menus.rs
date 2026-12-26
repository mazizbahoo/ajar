//! What is on another app's menu bar, read without opening a single menu.
//!
//! A classic menu belongs to Windows, which lets anyone read it. Newer apps draw their own and tell UI Automation;
//! those fill a menu only as it opens, so what such a bar offers is to open its menus.

use super::input::{app_name, out_of_reach};
use super::placing;
use crate::{Error, Result};
use ajar_core::menu_search::{read_label, Item, Node, MAX_DEPTH};
use ajar_core::tr;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{Interface, BSTR, PWSTR};

/// A huge menu is cut short instead of holding up the list.
const BUDGET: Duration = Duration::from_secs(1);

fn reachable(window: isize) -> Result<HWND> {
    let w = HWND(window as _);
    if out_of_reach(w) {
        return Err(Error(tr!("%@ runs as administrator, so its menus can’t be used.", app_name(w))));
    }
    if unsafe { IsHungAppWindow(w) }.as_bool() {
        return Err(Error(tr!("%@ is not responding, so its menus can’t be used.", app_name(w))));
    }
    Ok(w)
}

/// The window's own menu first, then what stands on its bar, if it has one.
pub fn read(window: isize) -> Result<Vec<Node>> {
    let w = reachable(window)?;
    let end = Instant::now() + BUDGET;
    let own = unsafe { GetSystemMenu(w, false) };
    let own = if own.is_invalid() { vec![] } else { classic(own, end, 0) };
    let mut roots = vec![Node { title: tr!("Window"), can_press: false, children: own, ..Default::default() }];
    let bar = unsafe { GetMenu(w) };
    let drawn = if bar.is_invalid() { vec![] } else { classic(bar, end, 0) };
    roots.extend(if drawn.is_empty() { automated(w, end) } else { drawn });
    Ok(roots)
}

/// Brings its window forward and presses the item. False when the menu has changed since it was read.
pub fn press(window: isize, item: &Item) -> Result<bool> {
    let w = reachable(window)?;
    placing::focus(window)?;
    let path: Vec<&str> = item.parents.iter().chain([&item.title]).map(String::as_str).collect();
    unsafe {
        let own = GetSystemMenu(w, false);
        if path[0] == tr!("Window") && !own.is_invalid() {
            if let Some((_, _, id)) = find(own, &path[1..]) {
                return Ok(PostMessageW(Some(w), WM_SYSCOMMAND, WPARAM(id as usize), LPARAM(0)).is_ok());
            }
        }
        let bar = GetMenu(w);
        if let Some((menu, at, id)) = (!bar.is_invalid()).then(|| find(bar, &path)).flatten() {
            let mut about = MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_STYLE, ..Default::default() };
            let by_place = GetMenuInfo(bar, &mut about).is_ok() && about.dwStyle.contains(MNS_NOTIFYBYPOS);
            let sent = match by_place {
                true => PostMessageW(Some(w), WM_MENUCOMMAND, WPARAM(at as usize), LPARAM(menu.0 as isize)),
                false => PostMessageW(Some(w), WM_COMMAND, WPARAM(id as usize & 0xFFFF), LPARAM(0)),
            };
            return Ok(sent.is_ok());
        }
    }
    Ok(press_automated(w, &path).unwrap_or(false))
}

// ---- Menus of Windows

struct Entry {
    node: Node,
    submenu: HMENU,
    id: u32,
}
fn entry(menu: HMENU, at: u32) -> Option<Entry> {
    let mut text = [0u16; 512];
    let mut about = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_STRING | MIIM_STATE | MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU,
        dwTypeData: PWSTR(text.as_mut_ptr()),
        cch: text.len() as u32,
        ..Default::default()
    };
    unsafe { GetMenuItemInfoW(menu, at, true, &mut about) }.ok()?;
    let length = (about.cch as usize).min(text.len());
    // An app that draws its items itself may keep anything but text there.
    let is_text = !about.fType.contains(MFT_OWNERDRAW);
    let (title, keycaps) = if is_text { read_label(&String::from_utf16_lossy(&text[..length])) } else { Default::default() };
    let node = Node {
        title,
        keycaps,
        // Greyed out and disabled are a bit each, and either is enough.
        is_enabled: about.fState.0 & MFS_DISABLED.0 == 0,
        is_separator: about.fType.contains(MFT_SEPARATOR),
        has_submenu: !about.hSubMenu.is_invalid(),
        ..Default::default()
    };
    Some(Entry { node, submenu: about.hSubMenu, id: about.wID })
}
fn entries(menu: HMENU) -> impl Iterator<Item = (u32, Entry)> {
    let count = unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32;
    (0..count).filter_map(move |at| Some((at, entry(menu, at)?)))
}
fn classic(menu: HMENU, end: Instant, depth: usize) -> Vec<Node> {
    let read = |(_, e): (u32, Entry)| {
        let children = if e.node.has_submenu && depth < MAX_DEPTH { classic(e.submenu, end, depth + 1) } else { vec![] };
        Node { children, ..e.node }
    };
    entries(menu).take_while(|_| Instant::now() < end).map(read).collect()
}
/// Its menu, its place there and its number, if it can be pressed.
fn find(menu: HMENU, path: &[&str]) -> Option<(HMENU, u32, u32)> {
    let (first, rest) = path.split_first()?;
    entries(menu).find_map(|(at, e)| {
        if e.node.has_submenu {
            // One without a name is not part of any path.
            let below = if e.node.title.is_empty() { path } else { rest };
            return (e.node.title.is_empty() || e.node.title == *first).then(|| find(e.submenu, below))?;
        }
        (rest.is_empty() && e.node.title == *first && Item::is_eligible(&e.node)).then_some((menu, at, e.id))
    })
}

// ---- Menus an app draws itself

struct Automation {
    all: IUIAutomation,
    items: IUIAutomationCondition,
    known: IUIAutomationCacheRequest,
}
impl Automation {
    fn new() -> Option<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let made: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            let _ = made.SetConnectionTimeout(BUDGET.as_millis() as u32);
            let _ = made.SetTransactionTimeout(BUDGET.as_millis() as u32);
            let all: IUIAutomation = made.cast().ok()?;
            let items = all.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_MenuItemControlTypeId.0.into()).ok()?;
            let known = all.CreateCacheRequest().ok()?;
            for p in [
                UIA_NamePropertyId, UIA_IsEnabledPropertyId, UIA_AcceleratorKeyPropertyId, UIA_AutomationIdPropertyId,
                UIA_IsInvokePatternAvailablePropertyId, UIA_IsExpandCollapsePatternAvailablePropertyId,
            ] {
                known.AddProperty(p).ok()?;
            }
            Some(Self { all, items, known })
        }
    }
    fn found(&self, below: &IUIAutomationElement, scope: TreeScope, what: &IUIAutomationCondition) -> Vec<IUIAutomationElement> {
        unsafe {
            let Ok(found) = below.FindAllBuildCache(scope, what, &self.known) else { return vec![] };
            (0..found.Length().unwrap_or(0)).filter_map(|i| found.GetElement(i).ok()).collect()
        }
    }
    /// What stands on the first bar that is not the title bar's.
    fn bar(&self, window: HWND) -> Vec<IUIAutomationElement> {
        unsafe {
            let Ok(root) = self.all.ElementFromHandle(window) else { return vec![] };
            let bar = UIA_MenuBarControlTypeId.0.into();
            let Ok(bars) = self.all.CreatePropertyCondition(UIA_ControlTypePropertyId, &bar) else { return vec![] };
            let bars = self.found(&root, TreeScope_Descendants, &bars);
            let is_own = |b: &IUIAutomationElement| b.CachedAutomationId().is_ok_and(|id| id == BSTR::from("SystemMenuBar"));
            let bars = bars.iter().filter(|b| !is_own(b)).map(|b| self.found(b, TreeScope_Children, &self.items));
            bars.into_iter().find(|items| !items.is_empty()).unwrap_or_default()
        }
    }
    fn node(&self, e: &IUIAutomationElement, depth: usize) -> Node {
        let has = |property| unsafe { e.GetCachedPropertyValue(property) }.is_ok_and(|v| bool::try_from(&v).unwrap_or(false));
        let opens = has(UIA_IsExpandCollapsePatternAvailablePropertyId);
        let (title, _) = read_label(&unsafe { e.CachedName() }.unwrap_or_default().to_string());
        Node {
            title,
            is_enabled: unsafe { e.CachedIsEnabled() }.is_ok_and(|b| b.as_bool()),
            can_press: opens || has(UIA_IsInvokePatternAvailablePropertyId),
            has_submenu: opens && depth > 0,
            keycaps: ajar_core::menu_search::keycaps(&unsafe { e.CachedAcceleratorKey() }.unwrap_or_default().to_string()),
            ..Default::default()
        }
    }
    fn read(&self, items: &[IUIAutomationElement], end: Instant, depth: usize) -> Vec<Node> {
        let one = |e: &IUIAutomationElement| {
            let goes_on = depth < MAX_DEPTH && Instant::now() < end;
            let below = if goes_on { self.found(e, TreeScope_Children, &self.items) } else { vec![] };
            Node { children: self.read(&below, end, depth + 1), ..self.node(e, depth) }
        };
        items.iter().take_while(|_| Instant::now() < end).map(one).collect()
    }
    fn find(&self, items: &[IUIAutomationElement], path: &[&str], depth: usize) -> Option<IUIAutomationElement> {
        let (first, rest) = path.split_first()?;
        items.iter().find_map(|e| {
            let node = self.node(e, depth);
            if node.title != *first {
                return None;
            }
            match rest.is_empty() {
                true => Item::is_eligible(&node).then(|| e.clone()),
                false => self.find(&self.found(e, TreeScope_Children, &self.items), rest, depth + 1),
            }
        })
    }
}
fn automated(window: HWND, end: Instant) -> Vec<Node> {
    Automation::new().map(|a| a.read(&a.bar(window), end, 0)).unwrap_or_default()
}
fn press_automated(window: HWND, path: &[&str]) -> Option<bool> {
    let a = Automation::new()?;
    let e = a.find(&a.bar(window), path, 0)?;
    unsafe {
        if let Ok(opens) = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
            return Some(opens.Expand().is_ok());
        }
        let press: IUIAutomationInvokePattern = e.GetCurrentPatternAs(UIA_InvokePatternId).ok()?;
        Some(press.Invoke().is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ajar_core::menu_search::{collect, without_window_menu};
    use std::sync::mpsc::{channel, Sender};
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;

    thread_local!(static CHOSEN: std::cell::RefCell<Option<Sender<(u32, usize)>>> = const { std::cell::RefCell::new(None) });
    unsafe extern "system" fn proc(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
        if m == WM_COMMAND || m == WM_SYSCOMMAND {
            CHOSEN.with(|c| c.borrow().as_ref().map(|c| c.send((m, a.0))));
            return LRESULT(0);
        }
        DefWindowProcW(w, m, a, b)
    }
    #[test]
    fn a_classic_menu_is_read_and_pressed() {
        let ((tell, told), (chosen, heard)) = (channel(), channel());
        let thread = std::thread::spawn(move || unsafe {
            CHOSEN.with(|c| *c.borrow_mut() = Some(chosen));
            let instance = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: w!("MenusTest"), ..Default::default() };
            RegisterClassW(&class);
            let (bar, file, export) = (CreateMenu().unwrap(), CreatePopupMenu().unwrap(), CreatePopupMenu().unwrap());
            AppendMenuW(file, MF_STRING, 11, w!("&New\tCtrl+N")).unwrap();
            AppendMenuW(file, MF_STRING | MF_GRAYED, 12, w!("&Save")).unwrap();
            AppendMenuW(file, MF_SEPARATOR, 0, None).unwrap();
            AppendMenuW(export, MF_STRING, 13, w!("&PDF")).unwrap();
            AppendMenuW(file, MF_POPUP, export.0 as usize, w!("&Export As")).unwrap();
            AppendMenuW(bar, MF_POPUP, file.0 as usize, w!("&File")).unwrap();
            let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
            let window = CreateWindowExW(Default::default(), w!("MenusTest"), w!("Menus"), style, 50, 50, 400, 300, None, Some(bar), Some(instance), None);
            tell.send((window.unwrap().0 as isize, GetCurrentThreadId())).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let (window, id) = told.recv().unwrap();
        let roots = read(window).unwrap();
        let items = collect(without_window_menu(&roots), || false);
        let paths: Vec<_> = items.iter().map(|i| (i.display_path(), i.keycaps.join("+"))).collect();
        assert_eq!(paths, [("File → New".into(), "Ctrl+N".into()), ("File → Export As → PDF".into(), String::new())]);
        let own = collect(&roots[..1], || false);
        assert!(own.len() >= 3, "{own:?}");
        // The test may not be let to the front; the item is pressed all the same then, or the reason is told.
        if press(window, &items[1]).is_ok_and(|pressed| pressed) {
            assert_eq!(heard.recv_timeout(Duration::from_secs(5)), Ok((WM_COMMAND, 13)));
            assert_eq!(press(window, &Item::new("Gone", &["File".into()], vec![])), Ok(false));
        }
        let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        thread.join().unwrap();
    }
}
