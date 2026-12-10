//! What the window shows when the NETWORK dies under it.
//!
//! The shell is a thin client: everything the user sees is served by a remote origin, so a
//! navigation that never lands is not an edge case — in a bar or a salon the line drops every few
//! days. Left to the platform, a dead load paints a **blank white window** on macOS (WKWebView
//! never finishes a failed provisional navigation) and the grey `ERR_INTERNET_DISCONNECTED` page
//! on Android. A Tauri window has no address bar and no reload button, so neither has a way out:
//! the till would be dead until somebody kills the app from the operating system. This module
//! moves the window to the bundled offline page and back to the origin when the network answers.
//!
//! ## Why a probe and not a load-failure callback
//!
//! There isn't one. Tauri 2 offers `on_navigation` (fires BEFORE the load) and `on_page_load`
//! (`Started`/`Finished`), and "finished" is not portable evidence: Android's WebView fires
//! `onPageFinished` for its own error page, so the load looks successful on precisely the platform
//! that shows that page. What IS portable is asking the network ourselves.
//!
//! The rule is deliberately about TRANSPORT, not about HTTP: any response at all — 200, 404, 502 —
//! means the network is up and the page in the window is the origin's own business (a 404 is
//! [`crate::hub_url::should_forget_hub`]'s problem, not this module's). Only a transport failure
//! (DNS, connect, timeout) means what the user is looking at cannot be us.
//!
//! ## What it costs
//!
//! Nothing while the network is fine. The guard probes once at start, once per remote navigation
//! (Back to a page the window left included), and then sleeps on a [`Notify`] with no timer at
//! all; it only polls — with backoff — while a failure is pending or the offline page is up, also
//! when Back brought the window to it from the history, which is exactly when someone is waiting
//! for the network to come back. That matters: this runs on
//! tablets on mobile data.
//!
//! A probe that fails right after a load says that load most likely failed too, even when the
//! network is back before a second probe could fail: a tablet that starts before its Wi-Fi is the
//! case. So the first answer after a failure loads the target again instead of trusting the window.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{Runtime, Url, WebviewWindow};
use tokio::sync::Notify;

/// How long a probe waits before calling the target unreachable. Short on purpose: this decides
/// how fast a dead till gets a screen it can act on.
const PROBE_TIMEOUT: Duration = Duration::from_secs(6);

/// Consecutive failed probes before the window is pulled off the target.
///
/// Two, not one: a single transport failure is also what a captive portal, a Wi-Fi roam or a DNS
/// hiccup looks like, and yanking somebody off a page that was working is its own bug. Two failures
/// spaced by [`retry_delay`] is ~5 s — under the time it takes to notice.
const OFFLINE_STRIKES: u32 = 2;

/// Which of the two screens the window is meant to be showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellScreen {
    /// The remote origin the user came for.
    Target,
    /// The bundled page that says the network is down and offers a way back.
    Offline,
}

/// What one probe of the target origin said. See the module note: transport, not HTTP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reachability {
    Online,
    Offline,
}

/// The screen the window must load, or `None` when what it shows is already right.
///
/// `consecutive_failures` is the run of failed probes this probe extends (`Offline`) or ends
/// (`Online`). Pure so the policy can be read (and mutated) without a webview: this is the whole
/// decision.
pub fn next_screen(
    current: ShellScreen,
    probe: Reachability,
    consecutive_failures: u32,
) -> Option<ShellScreen> {
    match (current, probe) {
        // Off the target only once the failure has repeated: see `OFFLINE_STRIKES`.
        (ShellScreen::Target, Reachability::Offline) if consecutive_failures >= OFFLINE_STRIKES => {
            Some(ShellScreen::Offline)
        }
        // Back on our own, the moment the network answers: nobody should have to reload anything.
        (ShellScreen::Offline, Reachability::Online) => Some(ShellScreen::Target),
        // Still on the target, but a probe found the network down right after it loaded, so the
        // window may be showing the platform's error page: it is loaded again, the way a browser
        // reloads its own error page when the connection comes back.
        (ShellScreen::Target, Reachability::Online) if consecutive_failures > 0 => {
            Some(ShellScreen::Target)
        }
        _ => None,
    }
}

/// How long to wait before probing again while the offline page is up: 2 s, 4 s, 8 s, 16 s, then
/// every 30 s. Fast enough that a blip is over before the user finishes reading the screen, slow
/// enough that an evening with the router unplugged is not a request per second.
pub fn retry_delay(consecutive_failures: u32) -> Duration {
    const CAP: u64 = 30;
    let seconds = 2u64
        .checked_pow(consecutive_failures.clamp(1, 8))
        .unwrap_or(CAP)
        .min(CAP);
    Duration::from_secs(seconds)
}

/// The URL of the app's OWN bundled page, as Tauri 2 serves the `frontendDist` assets.
///
/// Mirrors `tauri::manager::AppManager::tauri_protocol_url` (tauri 2.11.5), which is `pub(crate)`
/// and therefore cannot be asked at runtime: `wry` cannot register a custom scheme on Windows or
/// Android, so there the assets are served from `http://tauri.localhost` and everywhere else from
/// the `tauri://` scheme. Pinned by the test below; a drift shows up as the offline page not
/// appearing, so [`show`] also refuses to navigate to a URL it could not build.
pub fn bundled_page_url() -> Result<Url, tauri::Error> {
    let raw = if cfg!(windows) || cfg!(target_os = "android") {
        "http://tauri.localhost/index.html"
    } else {
        "tauri://localhost/index.html"
    };
    Url::parse(raw).map_err(tauri::Error::InvalidUrl)
}

/// The URL to probe for a target: its ORIGIN, not the page.
///
/// The page may be a deep route that legitimately 404s, and it may be heavy; the origin root
/// answers something as long as there is a network, which is the only question being asked.
pub fn probe_url(target: &Url) -> Url {
    target.join("/").unwrap_or_else(|_| target.clone())
}

/// Whether a URL the webview is navigating to is a REMOTE target worth watching.
///
/// Our own bundled page is not (navigating to it is what this module does), and neither is the
/// platform's error page (`chrome-error://`, `about:`). On Windows and Android the bundled page is
/// served over `http` from `tauri.localhost`, so the scheme alone is not enough to tell them apart.
pub fn remote_target(url: &Url) -> Option<Url> {
    if !matches!(url.scheme(), "http" | "https") || is_bundled_page(url) {
        return None;
    }
    Some(url.clone())
}

/// Whether `url` is the app's own bundled page, the offline screen, wherever Tauri serves it.
pub fn is_bundled_page(url: &Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        "http" | "https" => url.host_str() == Some("tauri.localhost"),
        _ => false,
    }
}

/// Where the window should be, and how the last few probes went.
struct NavState {
    target: Url,
    /// The remote page the window last finished loading, which is the one it shows.
    last_landed: Option<Url>,
    screen: ShellScreen,
    consecutive_failures: u32,
}

/// Shared between the guard task, the `on_navigation` and page-load handlers and the `shell_retry`
/// command.
pub struct ShellNav {
    state: Mutex<NavState>,
    /// Raised when something wants a probe NOW: a fresh navigation, or the retry button.
    wake: Notify,
}

impl ShellNav {
    pub fn new(target: Url) -> Self {
        Self {
            state: Mutex::new(NavState {
                target,
                last_landed: None,
                screen: ShellScreen::Target,
                consecutive_failures: 0,
            }),
            wake: Notify::new(),
        }
    }

    /// The origin the user is meant to be on.
    pub fn target(&self) -> Url {
        self.locked().target.clone()
    }

    pub fn screen(&self) -> ShellScreen {
        self.locked().screen
    }

    /// The webview navigated somewhere remote by itself (a link, a redirect, the login flow): that
    /// is the new target, and the slate on it is clean.
    pub fn set_target(&self, target: Url) {
        {
            let mut state = self.locked();
            if state.target == target && state.screen == ShellScreen::Target {
                // Same page again (a reload, a hash change): nothing to reset, but still worth a
                // probe — this is also the path a retry that succeeded comes back through.
                drop(state);
                self.wake.notify_one();
                return;
            }
            state.target = target;
            state.screen = ShellScreen::Target;
            state.consecutive_failures = 0;
        }
        self.wake.notify_one();
    }

    /// The window finished loading `target`. A page `on_navigation` never heard the window go to —
    /// Back takes it to one from the history — becomes the target here, as a navigation would make
    /// it; the page a navigation already made the target asks for no second probe.
    pub fn landed(&self, target: Url) {
        {
            let mut state = self.locked();
            state.last_landed = Some(target.clone());
            if state.target == target {
                return;
            }
        }
        self.set_target(target);
    }

    /// The window finished loading `url`, whichever way it got there.
    pub fn page_loaded(&self, url: &Url) {
        if let Some(target) = remote_target(url) {
            self.landed(target);
        } else if is_bundled_page(url) {
            self.offline_page_shown();
        }
    }

    /// The window shows the offline page. The guard usually put it there, but the page stays in the
    /// window's history after the guard takes the window back, and Back reaches it again with the
    /// network fine; the guard has to start asking, or the page stays up until the app is killed.
    pub fn offline_page_shown(&self) {
        {
            let mut state = self.locked();
            if state.screen == ShellScreen::Offline {
                return;
            }
            state.screen = ShellScreen::Offline;
        }
        log::info!("shell: the window is on the offline page without the guard sending it there");
        self.wake.notify_one();
    }

    /// The window did not load the page it was heading to (sent to the system browser, or refused,
    /// maybe after an allowed page answered with a redirect): it still shows the page it last
    /// finished loading, and that is where it is meant to be.
    pub fn stayed(&self) {
        let showing = self.locked().last_landed.clone();
        if let Some(page) = showing {
            self.landed(page);
        }
    }

    /// Fold one probe into the state and answer with the screen the window must move to.
    fn record(&self, probe: Reachability) -> (Option<ShellScreen>, Url, u32) {
        let mut state = self.locked();
        let run = match probe {
            // The answer ends the run of failures, but the decision still has to know it happened.
            Reachability::Online => std::mem::take(&mut state.consecutive_failures),
            Reachability::Offline => {
                state.consecutive_failures = state.consecutive_failures.saturating_add(1);
                state.consecutive_failures
            }
        };
        let moving = next_screen(state.screen, probe, run);
        if let Some(screen) = moving {
            state.screen = screen;
        }
        (moving, state.target.clone(), state.consecutive_failures)
    }

    /// A poisoned lock here would mean a panic inside a two-line critical section; the shell keeps
    /// going with the state as it was left rather than taking the window down with it.
    fn locked(&self) -> std::sync::MutexGuard<'_, NavState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Point the window at `screen`. The one place that navigates, so the mock-runtime test that
/// drives it is testing the real move and not a bool.
pub fn show<R: Runtime>(
    window: &WebviewWindow<R>,
    screen: ShellScreen,
    target: &Url,
) -> tauri::Result<()> {
    let destination = match screen {
        ShellScreen::Target => target.clone(),
        ShellScreen::Offline => bundled_page_url()?,
    };
    window.navigate(destination)
}

/// Ask the network whether `target`'s origin is reachable at all.
async fn probe(target: &Url) -> Reachability {
    let url = probe_url(target);
    // Async reqwest, NOT the blocking client: measured on Android API 37, a blocking request from
    // this crate never left the device (see `spawn_hub_liveness_check`, same trap).
    let client = match reqwest::Client::builder().timeout(PROBE_TIMEOUT).build() {
        Ok(client) => client,
        Err(e) => {
            // Nothing the user did, and nothing they can fix — but a shell that cannot build an
            // HTTP client would otherwise report "offline" forever with no trace of why.
            log::error!("shell: could not build the connectivity probe client: {e}");
            return Reachability::Offline;
        }
    };
    match client.head(url.as_str()).send().await {
        // Any answer means the network is up; what the answer SAYS is the origin's business.
        Ok(response) => {
            log::debug!("shell: {url} answered {}", response.status());
            Reachability::Online
        }
        Err(e) => {
            log::warn!("shell: {url} is unreachable: {}", with_causes(&e));
            Reachability::Offline
        }
    }
}

/// An error and every cause under it, outermost first. reqwest's own message only says the request
/// failed; what the network said (no such name, refused, timed out) is further down.
fn with_causes(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(deeper) = cause {
        text.push_str(": ");
        text.push_str(&deeper.to_string());
        cause = deeper.source();
    }
    text
}

/// One probe, applied to the window. Shared by the background guard and the retry button so both
/// take the same decision.
pub async fn probe_and_apply<R: Runtime>(window: &WebviewWindow<R>, nav: &ShellNav) -> Reachability {
    let target = nav.target();
    let reachability = probe(&target).await;
    let (moving, target, failures) = nav.record(reachability);

    if let Some(screen) = moving {
        log::info!("shell: network is {reachability:?} after {failures} probe(s); showing {screen:?}");
        if let Err(e) = show(window, screen, &target) {
            // The window stays where it was — blank on macOS, on the error page on Android. Loud,
            // because from the user's seat this is the failure the whole module exists to prevent.
            log::error!("shell: could not move the window to {screen:?}: {e}");
        }
    }
    reachability
}

/// «Try again» on the offline page. Only that page may call it (`capabilities/degraded.json`), so the
/// window is on it whatever the guard remembers: with the network answering, it always goes back.
pub async fn retry<R: Runtime>(window: &WebviewWindow<R>, nav: &ShellNav) -> Reachability {
    nav.offline_page_shown();
    let reachability = probe_and_apply(window, nav).await;
    log::info!("shell: «Try again» on the offline page found the network {reachability:?}");
    reachability
}

/// When to probe again after a probe, or `None` to sleep until something asks.
///
/// Pure so the schedule is testable: a guard that stops asking is indistinguishable from no guard
/// at all. It reads the failures as well as the screen, because keyed on the screen alone a first
/// failed probe leaves the window on the target with no timer and the confirming probe never comes.
pub fn next_probe_delay(screen: ShellScreen, consecutive_failures: u32) -> Option<Duration> {
    match (screen, consecutive_failures) {
        // Still stranded: keep asking, with backoff, so the window comes back by itself.
        (ShellScreen::Offline, failures) => Some(retry_delay(failures)),
        // A strike on the board and the window still on the target: the debounce of
        // [`OFFLINE_STRIKES`] is waiting for a SECOND probe, so somebody has to schedule it. Skip
        // this and the debounce silently means "never".
        (ShellScreen::Target, failures) if failures > 0 => Some(retry_delay(failures)),
        // On the target and reachable: no timer at all until something happens.
        (ShellScreen::Target, _) => None,
    }
}

/// Watch the connection for as long as the window lives.
///
/// Sleeps on [`ShellNav::wake`] while everything is fine, so a healthy till pays nothing for this;
/// polls with [`retry_delay`] only while a failure is pending or the offline page is up, so the
/// window comes back on its own.
pub fn spawn_connectivity_guard<R: Runtime>(window: WebviewWindow<R>, nav: Arc<ShellNav>) {
    tauri::async_runtime::spawn(async move {
        loop {
            // The first probe goes out with the first load: a tablet that starts before its Wi-Fi
            // fails that load at once, and a probe that waited could miss the outage entirely.
            probe_and_apply(&window, &nav).await;

            match next_probe_delay(nav.screen(), failures_of(&nav)) {
                // A wake during the wait cuts it short — that is the retry button and a fresh
                // navigation both.
                Some(delay) => {
                    let _ = tokio::time::timeout(delay, nav.wake.notified()).await;
                }
                None => nav.wake.notified().await,
            }
        }
    });
}

fn failures_of(nav: &ShellNav) -> u32 {
    nav.locked().consecutive_failures
}

#[cfg(test)]
mod tests;
