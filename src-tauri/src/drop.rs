//! Carrying a row out of the palette into another app.

use ajar_app::Drag;
use windows::core::{w, Result, HSTRING};
use windows::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE};
use windows::Win32::UI::Shell::*;

/// Returns once the button is let go, and says whether something took the row. Main thread only.
pub fn hand_over(owner: Option<HWND>, what: &Drag) -> Result<bool> {
    let effects = DROPEFFECT_COPY | DROPEFFECT_LINK;
    unsafe {
        let data: IDataObject = match what {
            Drag::File(path) | Drag::App(path) => {
                let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
                item.BindToHandler(None, &BHID_DataObject)?
            }
            Drag::Link { url, text } => {
                let data = with_text(text)?;
                put(&data, RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16, url)?;
                data
            }
            Drag::Text(text) => with_text(text)?,
        };
        Ok(SHDoDragDrop(owner, &data, None, effects)? != DROPEFFECT_NONE)
    }
}
unsafe fn with_text(text: &str) -> Result<IDataObject> {
    let data: IDataObject = SHCreateDataObject(None, None, None)?;
    put(&data, CF_UNICODETEXT.0, text)?;
    Ok(data)
}
unsafe fn put(data: &IDataObject, format: u16, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let memory: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
    let to = GlobalLock(memory) as *mut u16;
    std::ptr::copy_nonoverlapping(wide.as_ptr(), to, wide.len());
    let _ = GlobalUnlock(memory);
    let kind = FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: memory }, ..Default::default() };
    // Taken over by the object, unless it refused.
    data.SetData(&kind, &medium, true).inspect_err(|_| drop(GlobalFree(Some(memory))))
}
