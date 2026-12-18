//! The system's share menu with a file the shell staged in the app's cache.

use serde::{Deserialize, Serialize};
use tauri::Runtime;

use crate::{Error, ErploraAndroid};

/// Mirror of `ShareCommands.shareFile`. Only Rust calls it: it is in neither `build.rs` nor the
/// default permissions, so no page opens the menu except through the shell's `share_file`.
pub const SHARE_FILE_COMMAND: &str = "shareFile";

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShareFileArgs {
    source_path: String,
    name: String,
}

/// How the menu closed: `shared` is `false` when the person closed it without choosing where.
#[derive(Debug, Deserialize)]
pub struct SharedFile {
    pub shared: bool,
}

impl<R: Runtime> ErploraAndroid<R> {
    /// Opens the share menu with the file at `source_path`, shown as `name`.
    ///
    /// Blocks until the menu closes, which is as long as the person keeps it open: call it from a
    /// blocking thread, never from the main one (the call waits on the main looper).
    pub fn share_file(&self, source_path: &std::path::Path, name: &str) -> Result<SharedFile, Error> {
        #[cfg(target_os = "android")]
        {
            return self
                .0
                .run_mobile_plugin(
                    SHARE_FILE_COMMAND,
                    ShareFileArgs { source_path: source_path.display().to_string(), name: name.to_string() },
                )
                .map_err(|e| Error::PluginInvoke(e.to_string()));
        }
        #[cfg(not(target_os = "android"))]
        {
            // The shell only routes here on Android; elsewhere nothing was shared.
            let _ = (source_path, name);
            Err(Error::PluginInvoke("the share menu of this plugin is Android only".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn the_file_crosses_to_kotlin_under_the_keys_kotlin_reads() {
        let args = serde_json::to_value(ShareFileArgs { source_path: "/cache/share/tique.pdf".into(), name: "tique.pdf".into() })
            .expect("serializable");
        assert_eq!(args, serde_json::json!({ "sourcePath": "/cache/share/tique.pdf", "name": "tique.pdf" }));

        let kotlin = without_kotlin_comments(SHARE_COMMANDS_KT);
        assert!(
            kotlin.contains(&format!("fun {SHARE_FILE_COMMAND}(invoke: Invoke)")),
            "ShareCommands.kt has no `{SHARE_FILE_COMMAND}`: the share menu would never open"
        );
        for field in ["lateinit var sourcePath: String", "lateinit var name: String"] {
            assert!(kotlin.contains(field), "ShareFileArgs in ShareCommands.kt has no `{field}`");
        }
    }

    #[test]
    fn kotlin_answers_under_the_key_rust_reads() {
        assert!(
            without_kotlin_comments(SHARE_COMMANDS_KT).contains("put(\"shared\""),
            "ShareCommands.kt no longer answers `shared`"
        );
        let closed: SharedFile = serde_json::from_value(serde_json::json!({ "shared": false })).expect("readable");
        assert!(!closed.shared);
    }

    #[test]
    fn no_page_can_open_the_share_menu_by_itself() {
        for name in ["share_file", "share-file", "shareFile"] {
            assert!(!BUILD_RS.contains(name), "build.rs declares {name}");
            assert!(!DEFAULT_PERMISSIONS.contains(name), "the default permissions grant {name}");
        }
    }
}
