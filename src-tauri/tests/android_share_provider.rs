//! Guard on the provider the Android share menu hands the file out through.
//!
//! The plugin asks for `<package>.fileprovider` and stages the file in the app's cache, but the
//! provider is declared by the app's manifest, which only the release build compiles. If the two
//! drift apart, `FileProvider.getUriForFile` throws and «Share» fails on every tablet, with every
//! test green.

mod common;

use common::{code_of, read};

const APP_MANIFEST: &str = "src-tauri/gen/android/app/src/main/AndroidManifest.xml";
const FILE_PATHS: &str = "src-tauri/gen/android/app/src/main/res/xml/file_paths.xml";
const SHARE_COMMANDS: &str =
    "crates/tauri-plugin-erplora-android/android/src/main/java/com/erplora/android/ShareCommands.kt";

/// The `<provider>` tag of the manifest that is a `FileProvider`, if any.
fn file_provider(manifest: &str) -> Option<&str> {
    manifest.split("<provider").skip(1).find_map(|tag| {
        let tag = &tag[..tag.find("</provider>").unwrap_or(tag.len())];
        tag.contains("android:name=\"androidx.core.content.FileProvider\"").then_some(tag)
    })
}

#[test]
fn the_app_declares_the_provider_the_plugin_shares_through() {
    let manifest = read(APP_MANIFEST);
    let provider = file_provider(&manifest).expect("the app's manifest declares no FileProvider");

    assert!(
        provider.contains("android:authorities=\"${applicationId}.fileprovider\""),
        "the FileProvider is not `${{applicationId}}.fileprovider`: {provider}"
    );
    assert!(provider.contains("android:grantUriPermissions=\"true\""), "the FileProvider grants no read access");
    assert!(
        code_of(&read(SHARE_COMMANDS)).contains("\"$packageName.fileprovider\""),
        "ShareCommands.kt no longer asks for `<package>.fileprovider`"
    );
}

#[test]
fn the_provider_reaches_the_cache_the_shell_stages_the_file_in() {
    let paths = read(FILE_PATHS);

    assert!(
        paths.contains("<cache-path") && paths.contains("path=\".\""),
        "file_paths.xml no longer covers the app's cache: {paths}"
    );
}
