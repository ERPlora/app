//! A new version from Google Play: whether there is one, Play's own window to download it while
//! the app is in use, and the restart that installs it.

use serde::{Deserialize, Serialize};
use tauri::Runtime;

#[cfg(target_os = "android")]
use crate::Empty;
use crate::{Error, ErploraAndroid};

// The Kotlin commands (`PlayUpdateCommands`). Only Rust calls them: they are in neither `build.rs`
// nor the default permissions.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const PLAY_UPDATE_STATUS_COMMAND: &str = "playUpdateStatus";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const START_PLAY_UPDATE_COMMAND: &str = "startPlayUpdate";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const RESTART_FOR_PLAY_UPDATE_COMMAND: &str = "restartForPlayUpdate";

/// Mirror of `PlayUpdateCommands.UPDATE_FAILED`, the code Kotlin refuses with.
pub const PLAY_UPDATE_FAILED: &str = "play_update_failed";

#[cfg(not(target_os = "android"))]
const ANDROID_ONLY: &str = "Google Play is Android only";

#[derive(Debug, Deserialize)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
struct StartAnswer {
    accepted: bool,
}

/// `restartForPlayUpdate` resolves with no data (`invoke.resolve()` → `null`): read it as anything.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
type RestartAnswer = serde::de::IgnoredAny;

/// Where a new version from Google Play stands: `state` is `none`, `available`, `downloading` or
/// `ready` (downloaded, waiting for a restart), and `version` is the new one, absent with `none`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayUpdate {
    pub state: String,
    pub version: Option<String>,
}

impl PlayUpdate {
    /// Nothing to say: no new version, or nobody to ask.
    pub fn none() -> Self {
        Self { state: "none".into(), version: None }
    }
}

impl<R: Runtime> ErploraAndroid<R> {
    /// What Google Play says about a new version. Off Android there is no Google Play to ask.
    pub fn play_update_status(&self) -> Result<PlayUpdate, Error> {
        #[cfg(target_os = "android")]
        {
            return self
                .0
                .run_mobile_plugin::<PlayUpdate>(PLAY_UPDATE_STATUS_COMMAND, Empty {})
                .map_err(|e| Error::PluginInvoke(e.to_string()));
        }
        #[cfg(not(target_os = "android"))]
        Ok(PlayUpdate::none())
    }

    /// Opens Play's window for the new version: `true` once the person accepted the download,
    /// `false` if they declined or there is nothing to download any more.
    pub fn start_play_update(&self) -> Result<bool, Error> {
        #[cfg(target_os = "android")]
        {
            return self
                .0
                .run_mobile_plugin::<StartAnswer>(START_PLAY_UPDATE_COMMAND, Empty {})
                .map(|answer| answer.accepted)
                .map_err(|e| Error::PluginInvoke(e.to_string()));
        }
        #[cfg(not(target_os = "android"))]
        Err(Error::PluginInvoke(ANDROID_ONLY.into()))
    }

    /// Play installs the downloaded version and opens the app again in it.
    pub fn restart_for_play_update(&self) -> Result<(), Error> {
        #[cfg(target_os = "android")]
        {
            return self
                .0
                .run_mobile_plugin::<RestartAnswer>(RESTART_FOR_PLAY_UPDATE_COMMAND, Empty {})
                .map(|_| ())
                .map_err(|e| Error::PluginInvoke(e.to_string()));
        }
        #[cfg(not(target_os = "android"))]
        Err(Error::PluginInvoke(ANDROID_ONLY.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    const KOTLIN_COMMANDS: [&str; 3] = ["playUpdateStatus", "startPlayUpdate", "restartForPlayUpdate"];

    #[test]
    fn each_command_rust_asks_for_is_one_kotlin_answers() {
        let rust = production_rust();
        let kotlin = without_kotlin_comments(PLAY_UPDATE_COMMANDS_KT);
        for command in KOTLIN_COMMANDS {
            assert!(
                rust.contains(&format!("\"{command}\"")),
                "Rust never asks Kotlin for {command}"
            );
            assert!(
                kotlin.contains(&format!("fun {command}(invoke: Invoke)")),
                "PlayUpdateCommands.kt has no {command}"
            );
        }
    }

    #[test]
    fn no_page_can_ask_google_play_directly() {
        for command in KOTLIN_COMMANDS {
            assert!(!BUILD_RS.contains(command), "build.rs declares {command}");
            assert!(!DEFAULT_PERMISSIONS.contains(command), "the default permissions grant {command}");
        }
    }

    #[test]
    fn a_failed_update_is_refused_with_the_same_code_on_both_sides() {
        assert!(
            without_kotlin_comments(PLAY_UPDATE_COMMANDS_KT).contains(&format!("UPDATE_FAILED = \"{PLAY_UPDATE_FAILED}\"")),
            "PlayUpdateCommands.kt refuses with another code"
        );
    }

    #[test]
    fn kotlin_leaves_the_version_out_when_there_is_none() {
        // `JSObject.put(key, null)` drops the key.
        let none: PlayUpdate = serde_json::from_value(serde_json::json!({ "state": "none" })).expect("readable");
        assert_eq!(none, PlayUpdate::none());

        let ready: PlayUpdate =
            serde_json::from_value(serde_json::json!({ "state": "ready", "version": "1.1.44" })).expect("readable");
        assert_eq!(ready.version.as_deref(), Some("1.1.44"));
    }
}
