//! A new version of the Google Play copy, through Google Play's own in-app updates in flexible
//! mode: Play downloads it while the till keeps selling, and installs it only when the person
//! restarts. Google Play does not let an app it distributes update any other way.

use serde::Serialize;
use tauri_plugin_erplora_android::{Error as PluginError, ErploraAndroidExt, PlayUpdate};

use crate::ShellError;

/// The only copy Google Play distributes, and so the only one that asks it.
const PLAY: &str = "play";

/// What Play's window answered: whether the person accepted the download.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PlayUpdateStart {
    accepted: bool,
}

/// Runs `ask` off the async workers: a call to Google Play waits for Android's main thread.
async fn from_play<T, F>(ask: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, PluginError> + Send + 'static,
{
    match tauri::async_runtime::spawn_blocking(ask).await {
        Ok(answer) => answer.map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

async fn status_in<F>(channel: &str, ask: F) -> PlayUpdate
where
    F: FnOnce() -> Result<PlayUpdate, PluginError> + Send + 'static,
{
    if channel != PLAY {
        return PlayUpdate::none();
    }
    from_play(ask).await.unwrap_or_else(|e| {
        log::warn!("shell: Google Play did not say whether there is a new version ({e})");
        PlayUpdate::none()
    })
}

async fn start_in<F>(channel: &str, ask: F) -> Result<PlayUpdateStart, ShellError>
where
    F: FnOnce() -> Result<bool, PluginError> + Send + 'static,
{
    if channel != PLAY {
        return Err(ShellError::PlayUpdateFailed);
    }
    from_play(ask).await.map(|accepted| PlayUpdateStart { accepted }).map_err(|e| {
        log::warn!("shell: Google Play did not start the update ({e})");
        ShellError::PlayUpdateFailed
    })
}

async fn restart_in<F>(channel: &str, ask: F) -> Result<(), ShellError>
where
    F: FnOnce() -> Result<(), PluginError> + Send + 'static,
{
    if channel != PLAY {
        return Err(ShellError::PlayUpdateFailed);
    }
    from_play(ask).await.map_err(|e| {
        log::warn!("shell: Google Play did not install the update ({e})");
        ShellError::PlayUpdateFailed
    })
}

/// `erplora_play_update` — `{ state, version }`: `none`, `available`, `downloading` or `ready`
/// (downloaded, waiting for a restart), with the new version. Every copy but Google Play's, and a
/// Google Play that does not answer, says `none`.
#[tauri::command]
pub(crate) async fn erplora_play_update<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> PlayUpdate {
    status_in(crate::device::distribution_channel(), move || app.erplora_android().play_update_status()).await
}

/// `erplora_play_update_start` — Google Play's window for the new version: `{ accepted }`, or
/// `play_update_failed`. The download goes on while the app is in use.
#[tauri::command]
pub(crate) async fn erplora_play_update_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<PlayUpdateStart, ShellError> {
    start_in(crate::device::distribution_channel(), move || app.erplora_android().start_play_update()).await
}

/// `erplora_play_update_restart` — Google Play installs the downloaded version and opens the app
/// again in it; `play_update_failed` when there is none or Play refuses.
#[tauri::command]
pub(crate) async fn erplora_play_update_restart<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<(), ShellError> {
    restart_in(crate::device::distribution_channel(), move || app.erplora_android().restart_for_play_update()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tauri::async_runtime::block_on;

    fn available() -> PlayUpdate {
        PlayUpdate { state: "available".into(), version: Some("1.1.44".into()) }
    }

    fn play_down() -> PluginError {
        PluginError::PluginInvoke("play_update_failed".into())
    }

    /// `answer`, writing down in `asked` that Google Play was asked.
    fn noting<T: Send + 'static>(asked: &Arc<AtomicBool>, answer: T) -> impl FnOnce() -> T + Send + 'static {
        let asked = asked.clone();
        move || {
            asked.store(true, Ordering::SeqCst);
            answer
        }
    }

    #[test]
    fn a_copy_that_does_not_come_from_google_play_never_asks_it() {
        for channel in ["direct", "msstore"] {
            let asked = Arc::new(AtomicBool::new(false));

            assert_eq!(block_on(status_in(channel, noting(&asked, Ok(available())))), PlayUpdate::none());
            assert!(block_on(start_in(channel, noting(&asked, Ok(true)))).is_err());
            assert!(block_on(restart_in(channel, noting(&asked, Ok(())))).is_err());
            assert!(!asked.load(Ordering::SeqCst), "the {channel} copy asked Google Play");
        }
    }

    #[test]
    fn the_play_copy_says_what_google_play_says() {
        assert_eq!(block_on(status_in("play", || Ok(available()))), available());
    }

    #[test]
    fn when_google_play_does_not_answer_nothing_is_said() {
        assert_eq!(block_on(status_in("play", || Err(play_down()))), PlayUpdate::none());
    }

    #[test]
    fn the_page_learns_whether_the_person_accepted_the_download() {
        assert_eq!(block_on(start_in("play", || Ok(true))).ok(), Some(PlayUpdateStart { accepted: true }));
        assert_eq!(block_on(start_in("play", || Ok(false))).ok(), Some(PlayUpdateStart { accepted: false }));
    }

    #[test]
    fn a_start_or_a_restart_google_play_refused_reaches_the_page_by_its_code() {
        let start = block_on(start_in("play", || Err(play_down()))).expect_err("refused");
        let restart = block_on(restart_in("play", || Err(play_down()))).expect_err("refused");

        for refused in [start, restart] {
            assert_eq!(serde_json::to_value(&refused).unwrap(), "play_update_failed");
        }
        assert_eq!(ShellError::PlayUpdateFailed.to_string(), tauri_plugin_erplora_android::PLAY_UPDATE_FAILED);
    }

    #[test]
    fn a_restart_google_play_took_answers_nothing() {
        assert!(block_on(restart_in("play", || Ok(()))).is_ok());
    }

    const COMMANDS: [&str; 3] = ["erplora_play_update", "erplora_play_update_start", "erplora_play_update_restart"];

    #[test]
    fn only_the_linked_hub_may_ask_for_a_new_version_from_google_play() {
        let granted = |capability: &str| {
            let path = format!("{}/capabilities/{capability}.json", env!("CARGO_MANIFEST_DIR"));
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
        };
        let lib = include_str!("lib.rs");
        let handler = lib.split("generate_handler![").nth(1).and_then(|rest| rest.split(']').next()).unwrap_or_default();
        for command in COMMANDS {
            let permission = format!("\"allow-{}\"", command.replace('_', "-"));
            assert!(handler.contains(&format!("play_update::{command}")), "the app does not answer {command}");
            assert!(granted("default").contains(&permission), "the hub's pages are not granted {command}");
            for elsewhere in ["onboarding", "degraded"] {
                assert!(!granted(elsewhere).contains(&permission), "{elsewhere}.json grants {command}");
            }
        }
    }

    #[test]
    fn a_call_to_google_play_runs_off_the_async_workers() {
        // Each call waits for Android's main thread, and the start for the person's answer in Play's window.
        let source = include_str!("play_update.rs").split("#[cfg(test)]").next().unwrap_or_default();
        for helper in ["async fn status_in", "async fn start_in", "async fn restart_in"] {
            let body = source.split(helper).nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap_or_default();
            assert!(body.contains("from_play(ask)"), "{helper} asks Google Play some other way");
        }
        let from_play = source.split("async fn from_play").nth(1).unwrap_or_default();
        assert!(from_play.contains("spawn_blocking(ask)"), "Google Play is asked on an async worker");
    }
}
