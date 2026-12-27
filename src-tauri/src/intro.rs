//! The first run's opening: a sheet over the whole display, on which the logo comes near and lands where the guide has it.

use crate::windows_::guarded;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "intro";

/// `x` and `y` are the middle of the logo in the guide, which is not shown yet.
pub fn play(app: &AppHandle, x: f64, y: f64) -> tauri::Result<()> {
    let Some(guide) = app.get_webview_window("onboarding").filter(|_| app.get_webview_window(LABEL).is_none()) else { return Ok(()) };
    let Some(display) = guide.current_monitor()? else { return Ok(()) };
    let (at, size, scale) = (*display.position(), *display.size(), guide.scale_factor()?);
    // Its content's sides, for the frame reaches past what is seen of it, and its title bar's top.
    let (content, inside, frame) = (guide.inner_position()?, guide.inner_size()?, guide.outer_position()?);
    let left = (content.x - at.x) as f64 / scale;
    let top = (frame.y - at.y) as f64 / scale;
    let width = inside.width as f64 / scale;
    let height = (content.y - frame.y) as f64 / scale + inside.height as f64 / scale;
    let y = (content.y - at.y) as f64 / scale + y;
    let page = format!("index.html?view={LABEL}&x={}&y={y}&left={left}&top={top}&width={width}&height={height}", left + x);
    let sheet = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page.into()))
        .title(ajar_core::brand::NAME)
        .visible(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false);
    let sheet = guarded(sheet).build()?;
    sheet.set_ignore_cursor_events(true)?;
    sheet.set_position(PhysicalPosition::new(at.x, at.y))?;
    sheet.set_size(PhysicalSize::new(size.width, size.height))?;
    sheet.show()
}
pub fn end(app: &AppHandle) {
    if let Some(sheet) = app.get_webview_window(LABEL) {
        let _ = sheet.destroy();
    }
}
