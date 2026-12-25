//! Windows' own share window, for sending a file to a person or an app.

use windows::core::{factory, AgileReference, Interface, Result, HSTRING};
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile, StorageFolder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IDataTransferManagerInterop;

/// Off the main thread, since Windows answers from another one. The answer may cross to it.
pub fn item(path: &str) -> Result<AgileReference<IStorageItem>> {
    let name = HSTRING::from(path);
    let item: IStorageItem = if std::path::Path::new(path).is_dir() {
        StorageFolder::GetFolderFromPathAsync(&name)?.join()?.cast()?
    } else {
        StorageFile::GetFileFromPathAsync(&name)?.join()?.cast()?
    };
    AgileReference::new(&item)
}

pub fn show(owner: HWND, item: AgileReference<IStorageItem>) -> Result<()> {
    let title = item.resolve()?.Name()?;
    let interop: IDataTransferManagerInterop = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let manager: DataTransferManager = unsafe { interop.GetForWindow(owner) }?;
    let once = std::sync::Arc::new(std::sync::Mutex::new(0i64));
    let token = once.clone();
    let handler = TypedEventHandler::new(
        move |manager: windows::core::Ref<DataTransferManager>, args: windows::core::Ref<DataRequestedEventArgs>| {
            let data = args.ok()?.Request()?.Data()?;
            data.Properties()?.SetTitle(&title)?;
            let items: windows_collections::IIterable<IStorageItem> = vec![Some(item.resolve()?)].into();
            data.SetStorageItemsReadOnly(&items)?;
            // One window, one file: the next share brings its own.
            manager.ok()?.RemoveDataRequested(*token.lock().unwrap())
        },
    );
    *once.lock().unwrap() = manager.DataRequested(&handler)?;
    unsafe { interop.ShowShareUIForWindow(owner) }
}
