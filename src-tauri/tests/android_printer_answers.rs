//! Guard on the Android app hearing the printers' answers on the network.
//!
//! Android's Wi-Fi drops broadcast and multicast frames unless an app holds the Wi-Fi multicast
//! lock (Android Packet Filter). That is how printers answer when the app looks for them: mDNS
//! with multicast, and a Zywell network module (Iggual) with a broadcast that tells its MAC, by
//! which the app follows a printer the router moved to another address. Without the lock a moved
//! printer stops printing on the tablet and nothing says why.
//!
//! `MainActivity` takes the lock while it lives. It belongs to `:app`, which compiles only in the
//! release job, so dropping the call would be silent on every PR.

mod common;

use common::{code_of, function_body, read, MAIN_ACTIVITY};

const ON_CREATE: &str = "override fun onCreate(";
const ON_DESTROY: &str = "override fun onDestroy(";
const TAKE: &str = "createMulticastLock(";
const HOLD: &str = "acquire()";
const LET_GO: &str = "release()";

/// What is wrong with how an activity holds the multicast lock, if anything.
fn wiring_fault(source: &str) -> Option<&'static str> {
    let activity = code_of(source);
    let Some(created) = function_body(&activity, ON_CREATE) else {
        return Some("no longer overrides onCreate: nothing takes the Wi-Fi multicast lock");
    };
    if !(created.contains(TAKE) && created.contains(HOLD)) {
        return Some(
            "onCreate does not take and acquire the Wi-Fi multicast lock: the printers' broadcast \
             answers never reach the app, and a printer the router moves is lost",
        );
    }
    match function_body(&activity, ON_DESTROY) {
        Some(destroyed) if destroyed.contains(LET_GO) => None,
        _ => Some("onDestroy does not release the Wi-Fi multicast lock the activity took"),
    }
}

/// The whole promise: while the app is open it hears the printers' answers.
#[test]
fn the_activity_hears_the_printers_answers_while_it_lives() {
    let fault = wiring_fault(&read(MAIN_ACTIVITY));
    assert_eq!(fault, None, "{MAIN_ACTIVITY}");
}

/// Every way of dropping the lock that leaves its words in the file.
#[test]
fn a_lock_that_is_not_held_is_a_fault() {
    let wired = "override fun onCreate(savedInstanceState: Bundle?) {\n  \
                 super.onCreate(savedInstanceState)\n  \
                 lock = wifi?.createMulticastLock(\"erplora-printers\")?.apply { acquire() }\n}\n\
                 override fun onDestroy() {\n  lock?.release()\n  super.onDestroy()\n}\n";
    assert_eq!(wiring_fault(wired), None, "the guard must accept the real wiring");

    for (how, source) in [
        ("commented out", wired.replace("  lock = wifi", "  // lock = wifi")),
        ("made but never acquired", wired.replace("?.apply { acquire() }", "")),
        ("never released", wired.replace("lock?.release()", "")),
        (
            "moved to a function nobody calls",
            wired.replace("override fun onCreate(", "private fun unused("),
        ),
        ("no onDestroy at all", wired[..wired.find("override fun onDestroy").unwrap()].into()),
    ] {
        assert!(wiring_fault(&source).is_some(), "the guard let this through: {how}");
    }
}
