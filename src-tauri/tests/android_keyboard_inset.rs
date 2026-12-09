//! Guard on the Android window making room for the on-screen keyboard.
//!
//! The window is laid out edge-to-edge, and an edge-to-edge window is not resized for the keyboard:
//! `adjustResize` stops applying, and the keyboard is reported as an inset the app has to make
//! room for itself. Without it the WebView keeps its full height under the keyboard: on a Teclast
//! T70, with the keyboard open on the password field of the sign-in page, `innerHeight` and
//! `visualViewport.height` stayed at 776 CSS px and the field sat half under the keys.
//!
//! The room is made where the top strip is reserved, in `SystemBarInsets`: the WebView's container
//! is padded at the bottom by what the keyboard covers, so the WebView shrinks and Chromium scrolls
//! the field it is editing into view, as it did when the window itself was resized. What is
//! padded is then spent on the way down, so the page does not add the keyboard a second time.
//! None of it is reachable from a JVM unit test (`WindowInsetsCompat` needs the platform), so this
//! reads the code.

mod common;

use common::{code_of, read};

const INSETS_HELPER: &str =
    "crates/tauri-plugin-erplora-android/android/src/main/java/com/erplora/android/SystemBarInsets.kt";

#[test]
fn the_window_makes_room_for_the_keyboard() {
    let helper = code_of(&read(INSETS_HELPER));

    assert!(
        helper.contains("insets.getInsets(WindowInsetsCompat.Type.ime()).bottom"),
        "{INSETS_HELPER} must read how far up the keyboard reaches: without it the WebView keeps \
         its full height under the keys and the field being typed in stays covered",
    );
    assert!(
        helper.contains("target.updatePadding(top = reserved, bottom = keyboard)"),
        "{INSETS_HELPER} must pad the bottom of the WebView's container by the keyboard, so the \
         WebView shrinks and the field being typed in scrolls into view",
    );
}

/// What is padded for the keyboard must not reach the page as well.
///
/// The keyboard's inset covers the navigation bar too, so handing it down untouched would leave
/// `env(safe-area-inset-bottom)` reserving room under a page that already ends above the keys.
#[test]
fn the_room_made_for_the_keyboard_is_spent_on_the_way_down() {
    let helper = code_of(&read(INSETS_HELPER));

    assert!(
        helper.contains("insets.inset(0, reserved, 0, keyboard)"),
        "{INSETS_HELPER} hands the page the keyboard it already made room for: the page reserves \
         it a second time and leaves an empty band above the keys",
    );
}
