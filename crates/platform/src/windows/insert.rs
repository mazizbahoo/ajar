//! Reading what is selected in another app, and putting text at its caret.

use super::clipboard::{self, Loan};
use super::{caret, input, keys};
use crate::{Error, FrontApp, Insertion, Result};
use ajar_core::quick_actions::Selected;
use ajar_core::snippets::keywords::{standing, Standing};
use ajar_core::tr;
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow};

/// Longer text is pasted, for typing it would take too long to watch.
const TYPED: usize = 100;
/// Apps lose keys that come faster than this.
const BETWEEN: Duration = Duration::from_millis(8);
/// Enough of the text before the caret to see that a paste arrived.
const SEEN: usize = 64;

fn is_front(app: &FrontApp) -> bool {
    unsafe { GetForegroundWindow() }.0 as isize == app.window
}

pub fn selected(app: &FrontApp, may_copy: bool) -> Option<String> {
    match read(app) {
        Selected::Text(text) => Some(text),
        Selected::Unreadable if may_copy => copied(app),
        _ => None,
    }
}
pub fn read(app: &FrontApp) -> Selected {
    let window = HWND(app.window as _);
    if input::out_of_reach(window) {
        return Selected::Elevated;
    }
    if !input::bring_forward(window, true) {
        return Selected::Unreadable;
    }
    match caret::selected() {
        Some(text) if text.is_empty() => Selected::Empty,
        Some(text) => Selected::Text(text),
        None if caret::is_password() => Selected::Secret,
        None => Selected::Unreadable,
    }
}
pub fn text_around(app: &FrontApp) -> Option<(String, String)> {
    if is_front(app) { caret::text_around(512) } else { None }
}
pub fn copied(app: &FrontApp) -> Option<String> {
    // Where nothing tells what has the focus, it could be a password.
    if caret::is_secret() {
        return None;
    }
    let loan = Loan::take()?;
    if !is_front(app) || !input::press_with_ctrl(VK_C) {
        return None;
    }
    // An app that has nothing selected never answers, and what was there before is no answer.
    for _ in 0..40 {
        sleep(Duration::from_millis(25));
        if clipboard::change() != loan.change {
            let text = clipboard::plain_text();
            loan.give_back(clipboard::change());
            return text.filter(|t| !t.is_empty());
        }
    }
    None
}

pub fn insert(into: &FrontApp, what: &Insertion, allowed: &dyn Fn() -> bool) -> Result<bool> {
    let window = HWND(into.window as _);
    let by_hand = what.keyword.is_none();
    // What the user asked for by hand is answered; what a keyword set off just doesn't happen.
    let failed = |why: String| if by_hand { Err(Error(why)) } else { Ok(false) };
    let nowhere = || tr!("Couldn’t insert the text. Click into a text field and try again.");
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        return failed(nowhere());
    }
    if input::out_of_reach(window) {
        return failed(tr!("%@ runs as administrator, so nothing can be typed there.", into.name));
    }
    if !input::bring_forward(window, by_hand) {
        return failed(nowhere());
    }
    let allowed = || allowed() && is_front(into);
    if let Some(keyword) = &what.keyword {
        if !allowed() || !keyword_stands(keyword, window, &allowed) {
            return Ok(false);
        }
    }
    input::let_go();
    match deliver(what, &allowed) {
        true => Ok(true),
        false => failed(nowhere()),
    }
}

/// The app may still be drawing the last letter, so too little text is worth another look.
fn keyword_stands(keyword: &str, window: HWND, allowed: &dyn Fn() -> bool) -> bool {
    let length = keyword.chars().count();
    let mut unsure = !keys::composes(window);
    for _ in 0..8 {
        match caret::text_before(length).map(|t| standing(&t, keyword)) {
            Some(Standing::Matched) => return true,
            Some(Standing::Rejected) => return false,
            Some(Standing::Pending) => sleep(Duration::from_millis(5)),
            None => break,
        }
        unsure &= allowed();
    }
    unsure
}

fn deliver(what: &Insertion, allowed: &dyn Fn() -> bool) -> bool {
    let is_short = what.text.chars().count() <= TYPED && !what.text.contains(['\n', '\r', '\t']);
    let loan = if is_short { None } else { Loan::take().and_then(|l| l.lend(&what.text)) };
    if let Some(keyword) = &what.keyword {
        for _ in 0..ajar_core::snippets::keywords::Keyword::new("", keyword).length {
            if !allowed() || !input::press(VK_BACK) {
                return false;
            }
            sleep(BETWEEN);
        }
        // The app has to be done taking the keyword away before the text comes.
        sleep(Duration::from_millis(40));
    }
    let there = match loan {
        Some(loan) => paste(loan, allowed),
        None => write(&what.text, allowed),
    };
    there
        && (0..what.cursor_from_end).all(|_| {
            sleep(BETWEEN);
            allowed() && input::press(VK_LEFT)
        })
}
fn write(text: &str, allowed: &dyn Fn() -> bool) -> bool {
    let mut chunk: Vec<u16> = vec![];
    let mut chunks = vec![];
    for c in text.replace("\r\n", "\n").chars() {
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        if chunk.len() + units.len() > 4 || c == '\n' {
            chunks.push(std::mem::take(&mut chunk));
        }
        if c == '\n' {
            chunks.push(vec![b'\n' as u16]);
        } else {
            chunk.extend_from_slice(units);
        }
    }
    chunks.push(chunk);
    chunks.into_iter().filter(|c| !c.is_empty()).all(|c| {
        let done = allowed() && if c == [b'\n' as u16] { input::press(VK_RETURN) } else { input::write(&c) };
        sleep(BETWEEN);
        done
    })
}
fn paste(loan: Loan, allowed: &dyn Fn() -> bool) -> bool {
    let lent = clipboard::change();
    sleep(Duration::from_millis(80));
    let before = caret::text_before(SEEN);
    let mut there = allowed() && clipboard::change() == lent && input::press_with_ctrl(VK_V);
    if there {
        // The clipboard goes back only once the app has read it, which only its text can tell.
        there = false;
        for i in 0..80 {
            sleep(Duration::from_millis(25));
            if clipboard::change() != lent || !allowed() {
                break;
            }
            let now = before.as_ref().and_then(|_| caret::text_before(SEEN));
            if now.as_ref().is_some_and(|n| Some(n) != before.as_ref()) || (now.is_none() && i >= 15) {
                there = true;
                break;
            }
        }
    }
    loan.give_back(lent);
    there
}
