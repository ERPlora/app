//! Guard on Android's navigation bar staying hidden while the app is open (app#141).
//!
//! On a tablet with the three navigation buttons, the bottom bar (the app shortcuts plus back, home
//! and recents) stays on screen over the till: `dumpsys window` on a Teclast T70 shows
//! `type=navigationBars frame=[0,1302][2240,1400] visible=true`, 98 of the 1400 px. Till apps hide
//! it and let a swipe from the edge bring it back for a moment.
//!
//! The hiding lives in `HiddenNavigationBar` (plugin module), where the Kotlin unit tests reach it
//! on every PR. What no unit test can reach is the wiring: `MainActivity` belongs to `:app`, which
//! compiles only in the release job, so dropping the call would be silent. It goes where the window
//! gets the focus: that is the first moment the window knows its insets, which tell a bar of
//! buttons from gesture navigation, and Android shows the bar again whenever another window takes
//! the focus (a dialog, another app, the lock screen).

mod common;

use common::{code_of, function_body, read, MAIN_ACTIVITY};

const ON_FOCUS: &str = "override fun onWindowFocusChanged(";
const HIDE_ON_FOCUS: &str = "if (hasFocus) HiddenNavigationBar.hide(window)";

/// What is wrong with how an activity keeps the navigation bar hidden, if anything.
fn wiring_fault(source: &str) -> Option<&'static str> {
    let activity = code_of(source);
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
    let wired = "override fun onWindowFocusChanged(hasFocus: Boolean) {\n  \
                 super.onWindowFocusChanged(hasFocus)\n  \
                 if (hasFocus) HiddenNavigationBar.hide(window)\n}\n";
    assert_eq!(wiring_fault(wired), None, "the guard must accept the real wiring");

    for (how, source) in [
        ("commented out", wired.replace("  if (hasFocus)", "  // if (hasFocus)")),
        ("inside a block comment", format!("/*\n{wired}*/\n")),
        (
            "run when the window loses the focus instead",
            wired.replace("if (hasFocus)", "if (!hasFocus)"),
        ),
        (
            "moved to a function nobody calls",
            wired.replace(
                "  if (hasFocus) HiddenNavigationBar.hide(window)\n}\n",
                "}\nprivate fun hideBar() {\n  if (hasFocus) HiddenNavigationBar.hide(window)\n}\n",
            ),
        ),
        (
            "only in onCreate",
            "override fun onCreate(savedInstanceState: Bundle?) {\n  \
             if (hasFocus) HiddenNavigationBar.hide(window)\n}\n"
                .to_string(),
        ),
    ] {
        assert!(wiring_fault(&source).is_some(), "the guard must reject a call {how}");
    }
}
