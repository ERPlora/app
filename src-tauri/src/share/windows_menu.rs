//! Windows' share menu over the app's window, with one file.

use std::path::Path;
use std::sync::{Arc, Mutex};

use windows::core::{AgileReference, Interface, Ref, Result, HSTRING};
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IDataTransferManagerInterop;
use windows_collections::IIterable;

/// The staged file as the share menu takes it. Waits on the file system: call it off the window's
/// thread, and hand the answer to that thread.
pub fn load(path: &Path) -> Result<AgileReference<StorageFile>> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    AgileReference::new(&file)
}

/// Opens the menu over `window`; call it on the window's thread. Windows asks for the file once the
/// menu is open, on that same thread, and the request is answered once: the next share registers
/// its own file.
pub fn show(window: HWND, file: AgileReference<StorageFile>, title: &str) -> Result<()> {
    let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let manager: DataTransferManager = unsafe { interop.GetForWindow(window) }?;
    let registration = Arc::new(Mutex::new(None));
    let pending = Arc::clone(&registration);
    let title = HSTRING::from(title);
    let token = manager.DataRequested(&TypedEventHandler::new(
        move |sender: Ref<DataTransferManager>, args: Ref<DataRequestedEventArgs>| {
            if let Some(token) = pending.lock().ok().and_then(|mut slot| slot.take()) {
                sender.ok()?.RemoveDataRequested(token)?;
            }
            let data = args.ok()?.Request()?.Data()?;
            data.Properties()?.SetTitle(&title)?;
            let item: IStorageItem = file.resolve()?.cast()?;
            data.SetStorageItemsReadOnly(&IIterable::from(vec![Some(item)]))
        },
    ))?;
    if let Ok(mut slot) = registration.lock() {
        *slot = Some(token);
    }
    unsafe { interop.ShowShareUIForWindow(window) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_staged_file_loads_under_the_name_the_menu_shows() {
        let dir = std::env::temp_dir().join(format!("erplora-share-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temporary folder");
        let path = dir.join("tique-0042.pdf");
        std::fs::write(&path, b"%PDF-1.7").expect("staged");

        let file = load(&path).expect("loaded").resolve().expect("resolved");

        assert_eq!(file.Name().expect("named"), HSTRING::from("tique-0042.pdf"));
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}
