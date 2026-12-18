//! The way OUT to the device's share menu: a file the page holds, handed to WhatsApp, email…

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::downloads::file_from_page;
use crate::ShellError;

/// How the share menu closed, as far as the system says.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareOutcome {
    /// The person chose where to send the file.
    Shared,
    /// The person closed the menu without choosing.
    Dismissed,
    /// The menu is open and the system will not say what the person chooses (Windows).
    Opened,
}

#[derive(Debug, Serialize)]
pub struct SharedFile {
    pub outcome: ShareOutcome,
}

/// Whether this platform has a share menu the app opens. Elsewhere the page saves the file instead.
pub fn share_menu_available(target_os: &str) -> bool {
    matches!(target_os, "android" | "windows")
}

/// Android answers whether the person chose where to share.
pub fn android_outcome(shared: bool) -> ShareOutcome {
    if shared {
        ShareOutcome::Shared
    } else {
        ShareOutcome::Dismissed
    }
}

/// Writes the file to share as `<cache>/share/<name>`, the name the receiving app shows.
///
/// The receiving app reads the file after the menu has closed, so it cannot be removed then: the next
/// share removes it instead, and at most one shared file stays in the cache.
pub fn stage_for_sharing(cache_dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let dir = cache_dir.join("share");
    match std::fs::remove_dir_all(&dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// `share_file` — opens the system's share menu with a file the page holds, by the same road as
/// `save_download`: the bytes to the app's cache and the path to the system.
///
/// `share_unavailable` where there is no menu to open (macOS, Linux, iOS): the page saves the file
/// instead, as it does with an app older than this command.
#[tauri::command]
pub(crate) async fn share_file(
    app: tauri::AppHandle,
    window: tauri::Window,
    name: String,
    data_base64: String,
) -> Result<SharedFile, ShellError> {
    use tauri::Manager;

    if !share_menu_available(std::env::consts::OS) {
        return Err(ShellError::ShareUnavailable);
    }
    let Some((file_name, bytes)) = file_from_page(&name, &data_base64) else {
        log::warn!("shell: refused to share {name:?}: that is not a file");
        return Err(ShellError::ShareFailed(format!("{name:?} is not a file")));
    };
    let cache = app.path().app_cache_dir().map_err(failed)?;
    let staged = stage_for_sharing(&cache, &file_name, &bytes).map_err(failed)?;
    open_share_menu(app, window, staged, file_name)
        .await
        .inspect_err(|e| log::warn!("shell: could not share {name:?}: {e}"))
}

fn failed(e: impl std::fmt::Display) -> ShellError {
    ShellError::ShareFailed(e.to_string())
}

/// The menu answers once it closes, which takes as long as the person keeps it open: the wait is on
/// a blocking thread, never on an async worker the rest of the app's commands need.
#[cfg(target_os = "android")]
async fn open_share_menu(
    app: tauri::AppHandle,
    _window: tauri::Window,
    staged: PathBuf,
    name: String,
) -> Result<SharedFile, ShellError> {
    use tauri_plugin_erplora_android::ErploraAndroidExt as _;

    let answer = tauri::async_runtime::spawn_blocking(move || app.erplora_android().share_file(&staged, &name))
        .await
        .map_err(failed)?
        .map_err(failed)?;
    Ok(SharedFile { outcome: android_outcome(answer.shared) })
}

/// The file is loaded off the window's thread, because it waits on the file system; the menu opens
/// on it, because Windows only opens it there.
#[cfg(windows)]
async fn open_share_menu(
    app: tauri::AppHandle,
    window: tauri::Window,
    staged: PathBuf,
    name: String,
) -> Result<SharedFile, ShellError> {
    let file = tauri::async_runtime::spawn_blocking(move || windows_menu::load(&staged))
        .await
        .map_err(failed)?
        .map_err(failed)?;
    let (opened, answer) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = opened.send(windows_menu::show(&window, file, &name));
    })
    .map_err(failed)?;
    answer.await.map_err(failed)?.map_err(failed)?;
    Ok(SharedFile { outcome: ShareOutcome::Opened })
}

#[cfg(not(any(target_os = "android", windows)))]
async fn open_share_menu(
    _app: tauri::AppHandle,
    _window: tauri::Window,
    _staged: PathBuf,
    _name: String,
) -> Result<SharedFile, ShellError> {
    Err(ShellError::ShareUnavailable)
}

#[cfg(windows)]
mod windows_menu {
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use windows::core::{AgileReference, Interface, Ref, HSTRING};
    use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::{IStorageItem, StorageFile};
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;
    use windows_collections::IIterable;

    pub fn load(path: &Path) -> windows::core::Result<AgileReference<StorageFile>> {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.get()?;
        AgileReference::new(&file)
    }

    /// Opens the menu over `window`. Windows asks for the file once the menu is open, on this same
    /// thread, and the request is answered once: the next share registers its own file.
    pub fn show(window: &tauri::Window, file: AgileReference<StorageFile>, title: &str) -> Result<(), String> {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>().map_err(|e| e.to_string())?;
        let manager: DataTransferManager = unsafe { interop.GetForWindow(hwnd) }.map_err(|e| e.to_string())?;
        let registration = Arc::new(Mutex::new(None));
        let pending = Arc::clone(&registration);
        let title = HSTRING::from(title);
        let token = manager
            .DataRequested(&TypedEventHandler::new(
                move |sender: Ref<DataTransferManager>, args: Ref<DataRequestedEventArgs>| {
                    if let Some(token) = pending.lock().ok().and_then(|mut slot| slot.take()) {
                        sender.ok()?.RemoveDataRequested(token)?;
                    }
                    let data = args.ok()?.Request()?.Data()?;
                    data.Properties()?.SetTitle(&title)?;
                    let item: IStorageItem = file.resolve()?.cast()?;
                    data.SetStorageItemsReadOnly(&IIterable::from(vec![Some(item)]))
                },
            ))
            .map_err(|e| e.to_string())?;
        if let Ok(mut slot) = registration.lock() {
            *slot = Some(token);
        }
        unsafe { interop.ShowShareUIForWindow(hwnd) }.map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_cache() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("erplora-share-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temporary cache");
        dir
    }

    #[test]
    fn only_android_and_windows_have_a_share_menu_the_app_opens() {
        for os in ["android", "windows"] {
            assert!(share_menu_available(os), "{os} has a share menu");
        }
        for os in ["macos", "linux", "ios", "freebsd"] {
            assert!(!share_menu_available(os), "{os} must answer share_unavailable so the page saves the file");
        }
    }

    #[test]
    fn the_file_is_staged_in_the_cache_under_the_name_the_person_sees() {
        let cache = empty_cache();
        let staged = stage_for_sharing(&cache, "tique-0042.pdf", b"%PDF-1.7").expect("staged");
        assert_eq!(staged, cache.join("share").join("tique-0042.pdf"));
        assert_eq!(std::fs::read(&staged).expect("readable"), b"%PDF-1.7");
        std::fs::remove_dir_all(cache).expect("cleanup");
    }

    #[test]
    fn a_new_share_clears_the_file_the_last_one_left() {
        let cache = empty_cache();
        let first = stage_for_sharing(&cache, "tique-0041.pdf", b"one").expect("staged");
        let second = stage_for_sharing(&cache, "tique-0042.pdf", b"two").expect("staged");
        assert!(!first.exists(), "the file of the last share is still in the cache");
        assert!(second.exists());
        std::fs::remove_dir_all(cache).expect("cleanup");
    }

    #[test]
    fn android_says_whether_the_person_chose_where() {
        assert_eq!(android_outcome(true), ShareOutcome::Shared);
        assert_eq!(android_outcome(false), ShareOutcome::Dismissed);
    }

    #[test]
    fn the_share_command_checks_the_platform_and_the_file_before_it_writes() {
        // The command needs a live `AppHandle`, so the order is checked on its source.
        let source = include_str!("share.rs");
        let command = &source[source.find("async fn share_file").expect("share_file")..];
        let writes = command.find("stage_for_sharing").expect("share_file stages the file");
        for check in ["share_menu_available", "file_from_page"] {
            let at = command.find(check).unwrap_or_else(|| panic!("share_file no longer calls {check}"));
            assert!(at < writes, "share_file writes the file before {check}");
        }
    }

    #[test]
    fn what_is_not_a_file_is_not_shared() {
        assert_eq!(file_from_page("tique.pdf", "JVBERg=="), Some(("tique.pdf".into(), b"%PDF".to_vec())));
        assert_eq!(file_from_page("../tique.pdf", "JVBERg=="), None);
        assert_eq!(file_from_page("tique.pdf", "not base64!"), None);
    }

    #[test]
    fn the_page_reads_why_nothing_was_shared() {
        assert_eq!(serde_json::to_value(ShellError::ShareUnavailable).expect("serializable"), "share_unavailable");
        assert_eq!(
            serde_json::to_value(ShellError::ShareFailed("no space left".into())).expect("serializable"),
            "share_failed: no space left"
        );
    }

    #[test]
    fn the_page_reads_how_the_menu_closed() {
        for (outcome, word) in [
            (ShareOutcome::Shared, "shared"),
            (ShareOutcome::Dismissed, "dismissed"),
            (ShareOutcome::Opened, "opened"),
        ] {
            let answer = serde_json::to_value(SharedFile { outcome }).expect("serializable");
            assert_eq!(answer, serde_json::json!({ "outcome": word }));
        }
    }
}
