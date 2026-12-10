//! Guard on a window that never paints being restarted on Android (app#133).
//!
//! On MediaTek tablets, the first launch after the app is force-stopped gets its window, but the
//! system refuses to start the WebView's renderer, and the window stays white until somebody kills
//! the app. `BlankWindowRescue` and `AppRestart` (plugin module, where the Kotlin unit tests reach
//! them on every PR) watch the window and bring the app back in a new process. What no unit test
//! can reach is the wiring: `MainActivity` belongs to `:app`, which compiles only in the release
//! job, and the restart only works from a process of its own, which only the manifest can give.

mod common;
mod xml;

use common::{code_of, function_body, read, MAIN_ACTIVITY};
use xml::{element, opening_tag, without_comments};

const PLUGIN_MANIFEST: &str =
    include_str!("../../crates/tauri-plugin-erplora-android/android/src/main/AndroidManifest.xml");

const ON_WEBVIEW_CREATE: &str = "override fun onWebViewCreate(webView: WebView)";
const WATCH: &str = "BlankWindowRescue.watch(this, webView)";
const SUPER: &str = "super.onWebViewCreate(webView)";
const RESTART_ACTIVITY: &str = "com.erplora.android.RestartActivity";

/// What is wrong with how the activity hands its WebView to the rescue, if anything.
fn wiring_fault(source: &str) -> Option<&'static str> {
    let activity = code_of(source);
    let Some(body) = function_body(&activity, ON_WEBVIEW_CREATE) else {
        return Some("no longer overrides onWebViewCreate: nobody watches whether the window paints");
    };
    if !body.contains(WATCH) {
        return Some("onWebViewCreate does not start BlankWindowRescue: a window that never paints stays white");
    }
    if !body.contains(SUPER) {
        return Some("onWebViewCreate no longer calls super: whatever Tauri hangs there would be lost");
    }
    None
}

/// What is wrong with how the plugin declares the activity that restarts the app, if anything.
fn manifest_fault(manifest: &str) -> Option<&'static str> {
    let manifest = without_comments(manifest);
    let Some(restart) = element(&manifest, "activity", RESTART_ACTIVITY) else {
        return Some("the plugin manifest does not declare RestartActivity: the restart would crash the app");
    };
    let tag = opening_tag(restart);
    if !tag.contains("android:process=\":restart\"") {
        return Some("RestartActivity runs in the app's process: ending that process would end the restart too");
    }
    if !tag.contains("android:taskAffinity=\"\"") {
        return Some(
            "RestartActivity joins the app's task: the app has to go to the background, with its state kept, \
             to come back in a new process",
        );
    }
    if !tag.contains("android:exported=\"false\"") {
        return Some("RestartActivity is open to other apps: any of them could restart the till");
    }
    None
}

/// The whole promise: a window that never paints gets a second launch without anyone killing the app.
#[test]
fn a_window_that_never_paints_is_watched_and_can_be_restarted() {
    assert_eq!(wiring_fault(&read(MAIN_ACTIVITY)), None, "{MAIN_ACTIVITY}");
    assert_eq!(manifest_fault(PLUGIN_MANIFEST), None, "plugin AndroidManifest.xml");
}

#[test]
fn a_watch_that_does_not_run_is_a_fault() {
    let wired = "override fun onWebViewCreate(webView: WebView) {\n  \
                 super.onWebViewCreate(webView)\n  \
                 BlankWindowRescue.watch(this, webView)\n}\n";
    assert_eq!(wiring_fault(wired), None, "the guard must accept the real wiring");

    for (how, source) in [
        ("commented out", wired.replace("  BlankWindowRescue", "  // BlankWindowRescue")),
        ("inside a block comment", format!("/*\n{wired}*/\n")),
        (
            "moved to a function nobody calls",
            "override fun onWebViewCreate(webView: WebView) {\n  \
             super.onWebViewCreate(webView)\n}\n\
             private fun rescue(webView: WebView) {\n  \
             BlankWindowRescue.watch(this, webView)\n}\n"
                .to_string(),
        ),
        ("without super", wired.replace("  super.onWebViewCreate(webView)\n", "")),
        ("no override at all", "class MainActivity : TauriActivity() {\n}\n".to_string()),
    ] {
        assert!(wiring_fault(&source).is_some(), "the guard let this through: {how}");
    }
}

#[test]
fn a_restart_that_cannot_outlive_the_app_is_a_fault() {
    let declared = "<application>\n<activity\n android:name=\"com.erplora.android.RestartActivity\"\n \
                    android:process=\":restart\"\n android:taskAffinity=\"\"\n android:exported=\"false\" />\n\
                    </application>\n";
    assert_eq!(manifest_fault(declared), None, "the guard must accept the real declaration");

    for (how, manifest) in [
        ("commented out", format!("<!--\n{declared}-->\n")),
        ("in the app's process", declared.replace(" android:process=\":restart\"\n", "")),
        ("in the app's task", declared.replace(" android:taskAffinity=\"\"\n", "")),
        ("open to other apps", declared.replace("android:exported=\"false\"", "android:exported=\"true\"")),
        ("not declared", "<application>\n</application>\n".to_string()),
    ] {
        assert!(manifest_fault(&manifest).is_some(), "the guard let this through: {how}");
    }
}
