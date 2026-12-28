use ajar_core::tr;
use crate::windows::wide;
use crate::{Error, Result};
use windows::core::{implement, Ref, HRESULT, PCWSTR};
use windows::Win32::Foundation::{E_ABORT, ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::Shell::*;

pub fn recycle(path: &str) -> Result<()> {
    let name = path.rsplit(['\\', '/']).find(|p| !p.is_empty()).unwrap_or(path);
    let path = wide(path);
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None)
            .map_err(|_| Error(format!("{name} is no longer there.")))?;
        let run = || -> windows::core::Result<bool> {
            let work: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            work.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOFX_RECYCLEONDELETE)?;
            let guard: IFileOperationProgressSink = OnlyToTheBin.into();
            work.DeleteItem(&item, &guard)?;
            work.PerformOperations()?;
            Ok(!work.GetAnyOperationsAborted()?.as_bool())
        };
        match run() {
            Ok(true) => Ok(()),
            Err(e) if e.code() == HRESULT::from_win32(ERROR_SHARING_VIOLATION.0) => {
                Err(Error(format!("{name} is open in another app.")))
            }
            Err(e) if e.code() == HRESULT::from_win32(ERROR_ACCESS_DENIED.0) => {
                Err(Error(tr!("You don’t have permission to move %@.", name)))
            }
            _ => Err(Error(tr!("Windows could not move %@ to the Recycle Bin.", name))),
        }
    }
}

/// Refuses a deletion Windows would make for good, as on a drive without a Recycle Bin.
#[implement(IFileOperationProgressSink)]
struct OnlyToTheBin;

type Done = windows::core::Result<()>;
type Item<'a> = Ref<'a, IShellItem>;
impl IFileOperationProgressSink_Impl for OnlyToTheBin_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Item) -> Done {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 {
            Ok(())
        } else {
            Err(E_ABORT.into())
        }
    }
    fn StartOperations(&self) -> Done {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Done {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Item, _: &PCWSTR) -> Done {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> Done {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> Done {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Item, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Item, _: &PCWSTR) -> Done {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Item, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Done {
        Ok(())
    }
    fn ResetTimer(&self) -> Done {
        Ok(())
    }
    fn PauseTimer(&self) -> Done {
        Ok(())
    }
    fn ResumeTimer(&self) -> Done {
        Ok(())
    }
}
