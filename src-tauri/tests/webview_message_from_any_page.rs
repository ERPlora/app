//! A message from the page never takes the whole app down, whatever address the window shows.
//!
//! wry hands the app each message of a page with the window's address beside it. Until 0.56.1 it
//! took for granted that the address was one of the web: on Android, with a photo open at its
//! `blob:` address, the next message aborted the process, and the till vanished from the screen.
//! Since then a message from such a page is dropped. The code is wry's and runs only on a device,
//! so what this test holds is the version the app is built with.

mod common;

/// The first wry that drops a message whose page has no web address instead of aborting.
const DROPS_IT_SINCE: (u64, u64, u64) = (0, 56, 1);

/// Every version of `name` in the lockfile.
fn locked(name: &str) -> Vec<(u64, u64, u64)> {
    let lockfile = common::read("Cargo.lock");
    let wanted = format!("name = \"{name}\"");
    lockfile
        .split("[[package]]")
        .filter(|package| package.lines().any(|line| line.trim() == wanted))
        .map(|package| {
            let version = package
                .lines()
                .find_map(|line| line.strip_prefix("version = \""))
                .unwrap_or_else(|| panic!("{name} has no version in Cargo.lock"));
            let mut parts = version
                .trim_end_matches('"')
                .split(['.', '-', '+'])
                .map(|part| part.parse().unwrap_or(0));
            let mut next = || parts.next().unwrap_or(0);
            (next(), next(), next())
        })
        .collect()
}

#[test]
fn the_app_is_built_with_a_wry_that_drops_a_message_from_a_page_without_a_web_address() {
    let versions = locked("wry");
    assert!(!versions.is_empty(), "wry is not in Cargo.lock");
    for version in versions {
        assert!(
            version >= DROPS_IT_SINCE,
            "wry {version:?} aborts the app when a page at a `blob:` address sends it a message; \
             it has to be {DROPS_IT_SINCE:?} or later"
        );
    }
}
