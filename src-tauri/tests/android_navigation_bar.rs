//! Guard on Android's navigation bar staying hidden while the app is open (app#141).
//!
//! On a tablet with the three navigation buttons, the bottom bar (the app shortcuts plus back, home
//! and recents) stays on screen over the till: `dumpsys window` on a Teclast T70 shows
//! `type=navigationBars frame=[0,1302][2240,1400] visible=true`, 98 of the 1400 px. Till apps hide
//! it and let a swipe from the edge bring it back for a moment.
//!
//! The hiding lives in `HiddenNavigationBar` (plugin module), where the Kotlin unit tests reach it
//! on every PR. What no unit test can reach is the wiring: `MainActivity` belongs to `:app`, which
//! compiles only in the release job, so dropping a call would be silent. Both calls matter:
//! `onCreate` hides the bar from the first frame, and Android shows it again whenever another
//! window takes the focus (a dialog, another app, the lock screen), so the activity hides it again
//! each time its window gets the focus back.

mod common;

use common::{code_of, function_body, read, MAIN_ACTIVITY};

const ON_CREATE: &str = "override fun onCreate(";
const ON_FOCUS: &str = "override fun onWindowFocusChanged(";
const HIDE: &str = "HiddenNavigationBar.hide(window)";
const HIDE_ON_FOCUS: &str = "if (hasFocus) HiddenNavigationBar.hide(window)";

/// What is wrong with how an activity keeps the navigation bar hidden, if anything.
fn wiring_fault(source: &str) -> Option<&'static str> {
    let activity = code_of(source);
    if !function_body(&activity, ON_CREATE).is_some_and(|body| body.contains(HIDE)) {
        return Some(
            "onCreate does not hide the navigation bar: it stays over the till from the first \
             frame (app#141)",
        );
    }
    if !function_body(&activity, ON_FOCUS).is_some_and(|body| body.contains(HIDE_ON_FOCUS)) {
        return Some(
            "onWindowFocusChanged does not hide the navigation bar again when the window gets the \
             focus back: after a dialog or a trip to another app the bar stays on screen (app#141)",
        );
    }
    None
}

/// The whole user-visible promise: with the app open, Android's bottom bar is out of the way, and
/// it is still out of the way after a dialog, the keyboard or another app.
#[test]
fn the_navigation_bar_stays_hidden_while_the_app_is_open() {
    let fault = wiring_fault(&read(MAIN_ACTIVITY));
    assert_eq!(fault, None, "{MAIN_ACTIVITY}");
}

/// Every way of dropping a call that leaves its words in the file.
#[test]
fn a_call_that_does_not_run_is_a_fault() {
    let wired = "override fun onCreate(savedInstanceState: Bundle?) {\n  \
                 super.onCreate(savedInstanceState)\n  \
                 HiddenNavigationBar.hide(window)\n}\n\
                 override fun onWindowFocusChanged(hasFocus: Boolean) {\n  \
                 super.onWindowFocusChanged(hasFocus)\n  \
                 if (hasFocus) HiddenNavigationBar.hide(window)\n}\n";
    assert_eq!(wiring_fault(wired), None, "the guard must accept the real wiring");

    for (how, source) in [
        (
            "commented out in onCreate",
            wired.replacen("  HiddenNavigationBar", "  // HiddenNavigationBar", 1),
        ),
        (
            "commented out in onWindowFocusChanged",
            wired.replace("  if (hasFocus)", "  // if (hasFocus)"),
        ),
        ("inside a block comment", format!("/*\n{wired}*/\n")),
        (
            "run when the window loses the focus instead",
            wired.replace("if (hasFocus)", "if (!hasFocus)"),
        ),
        (
            "moved to a function nobody calls",
            wired.replacen(
                "  HiddenNavigationBar.hide(window)\n}\n",
                "}\nprivate fun hideBar() {\n  HiddenNavigationBar.hide(window)\n}\n",
                1,
            ),
        ),
        (
            "without onWindowFocusChanged",
            "override fun onCreate(savedInstanceState: Bundle?) {\n  \
             HiddenNavigationBar.hide(window)\n}\n"
                .to_string(),
        ),
    ] {
        assert!(wiring_fault(&source).is_some(), "the guard must reject a call {how}");
    }
}
