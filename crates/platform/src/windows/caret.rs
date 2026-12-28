//! What UI Automation knows of the text around the caret. Nothing read here is ever kept or written down.

use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows_core::Interface;

/// An app that hangs must not hang us with it.
const PATIENCE_MS: u32 = 400;
/// More than this is no selection anyone fills a template with.
const MAX_SELECTION: i32 = 200_000;

fn focused() -> Option<IUIAutomationElement> {
    thread_local!(static AUTOMATION: Option<IUIAutomation> = unsafe {
        // A thread that already lives another way keeps its way; both work.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let made: Option<IUIAutomation2> = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok();
        made.and_then(|a| {
            let _ = a.SetConnectionTimeout(PATIENCE_MS);
            let _ = a.SetTransactionTimeout(PATIENCE_MS);
            a.cast().ok()
        })
    });
    AUTOMATION.with(|a| unsafe { a.as_ref()?.GetFocusedElement() }.ok())
}

/// No answer counts as a yes, for a password must never be read.
pub fn is_secret() -> bool {
    focused().and_then(|e| unsafe { e.CurrentIsPassword() }.ok()).is_none_or(|b| b.as_bool())
}
/// Only where the app says so.
pub fn is_password() -> bool {
    focused().and_then(|e| unsafe { e.CurrentIsPassword() }.ok()).is_some_and(|b| b.as_bool())
}

fn selection() -> Option<IUIAutomationTextRange> {
    unsafe {
        let element = focused()?;
        if element.CurrentIsPassword().ok()?.as_bool() {
            return None;
        }
        let text: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let ranges = text.GetSelection().ok()?;
        (ranges.Length().ok()? > 0).then(|| ranges.GetElement(0).ok())?
    }
}
/// None where the app doesn't tell; empty where nothing is selected.
pub fn selected() -> Option<String> {
    let text = unsafe { selection()?.GetText(MAX_SELECTION) }.ok()?.to_string();
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}
/// At most `count` characters before the caret.
pub fn text_before(count: usize) -> Option<String> {
    unsafe {
        let selected = selection()?;
        let range = selected.Clone().ok()?;
        range.MoveEndpointByRange(TextPatternRangeEndpoint_End, &selected, TextPatternRangeEndpoint_Start).ok()?;
        range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -(count as i32)).ok()?;
        Some(range.GetText(count as i32 * 8).ok()?.to_string())
    }
}
/// At most `count` characters on each side of what is selected.
pub fn text_around(count: usize) -> Option<(String, String)> {
    let before = text_before(count)?;
    unsafe {
        let selected = selection()?;
        let range = selected.Clone().ok()?;
        range.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &selected, TextPatternRangeEndpoint_End).ok()?;
        range.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, count as i32).ok()?;
        Some((before, range.GetText(count as i32 * 8).ok()?.to_string()))
    }
}
