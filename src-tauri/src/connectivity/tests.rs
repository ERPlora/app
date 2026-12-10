use super::*;

// ── The decision ─────────────────────────────────────────────────────────────────────────────

#[test]
fn one_failed_probe_does_not_move_the_window() {
    // A single transport failure is also a Wi-Fi roam or a captive portal waking up. Pulling
    // the user off a page that was working would be a bug of our own making.
    assert_eq!(
        next_screen(ShellScreen::Target, Reachability::Offline, 1),
        None
    );
}

#[test]
fn a_repeated_failure_takes_the_window_to_the_offline_page() {
    assert_eq!(
        next_screen(ShellScreen::Target, Reachability::Offline, OFFLINE_STRIKES),
        Some(ShellScreen::Offline)
    );
    assert_eq!(
        next_screen(ShellScreen::Target, Reachability::Offline, 9),
        Some(ShellScreen::Offline)
    );
}

#[test]
fn the_window_returns_to_the_target_on_the_first_answer() {
    // No strikes on the way back: the moment the network answers, the user gets their till.
    assert_eq!(
        next_screen(ShellScreen::Offline, Reachability::Online, 0),
        Some(ShellScreen::Target)
    );
}

#[test]
fn an_answer_after_a_failure_loads_the_target_again() {
    // The window is on the target, but what it shows was loaded while a probe found the
    // network down: the platform's error page, a blank window. Only loading it again fixes it.
    assert_eq!(
        next_screen(ShellScreen::Target, Reachability::Online, 1),
        Some(ShellScreen::Target)
    );
}

#[test]
fn a_screen_that_is_already_right_is_left_alone() {
    // Navigating on every probe would reload the till's page every few seconds.
    assert_eq!(
        next_screen(ShellScreen::Target, Reachability::Online, 0),
        None
    );
    assert_eq!(
        next_screen(ShellScreen::Offline, Reachability::Offline, 7),
        None
    );
}

#[test]
fn the_backoff_grows_and_then_stops_growing() {
    assert_eq!(retry_delay(1), Duration::from_secs(2));
    assert_eq!(retry_delay(2), Duration::from_secs(4));
    assert_eq!(retry_delay(3), Duration::from_secs(8));
    assert_eq!(retry_delay(4), Duration::from_secs(16));
    // A router left unplugged overnight must not become a request per second, and must not
    // overflow into a wait nobody ever wakes from either.
    assert_eq!(retry_delay(5), Duration::from_secs(30));
    assert_eq!(retry_delay(u32::MAX), Duration::from_secs(30));
    // Zero can only reach here through a caller bug; it must still be a wait, not a spin.
    assert_eq!(retry_delay(0), Duration::from_secs(2));
}

#[test]
fn a_first_failure_still_schedules_the_probe_that_would_confirm_it() {
    // With the schedule keyed on the SCREEN alone, the first failed probe leaves the window on
    // `Target`, so the guard goes back to sleep on the `Notify` with no timer — and the second
    // strike, the one `OFFLINE_STRIKES` is waiting for, never comes. The debounce has to cost
    // a wait, not the whole feature.
    assert_eq!(
        next_probe_delay(ShellScreen::Target, 1),
        Some(retry_delay(1)),
        "a strike on the board with no probe scheduled means the debounce never resolves"
    );
}

#[test]
fn a_clean_target_costs_no_timer_at_all() {
    // A healthy till must not poll: this runs on tablets on mobile data.
    assert_eq!(next_probe_delay(ShellScreen::Target, 0), None);
}

#[test]
fn the_offline_page_keeps_asking_with_backoff() {
    assert_eq!(next_probe_delay(ShellScreen::Offline, 2), Some(retry_delay(2)));
    assert_eq!(next_probe_delay(ShellScreen::Offline, 9), Some(retry_delay(9)));
}

// ── What gets probed, and what counts as a target ────────────────────────────────────────────

#[test]
fn the_probe_asks_the_origin_and_not_the_page() {
    let target = Url::parse("https://panaderia.a.erplora.com/pos/tickets?shell=1").unwrap();
    assert_eq!(
        probe_url(&target).as_str(),
        "https://panaderia.a.erplora.com/"
    );
    // A dev hub on loopback keeps its port, or the probe would ask a server that is not there.
    let dev = Url::parse("http://127.0.0.1:8787/some/route").unwrap();
    assert_eq!(probe_url(&dev).as_str(), "http://127.0.0.1:8787/");
}

#[test]
fn our_own_pages_are_never_taken_for_a_target() {
    // The guard navigates to these; taking one for the target would make the offline page
    // probe ITSELF and never come back.
    assert_eq!(remote_target(&Url::parse("tauri://localhost/index.html").unwrap()), None);
    assert_eq!(
        remote_target(&Url::parse("http://tauri.localhost/index.html").unwrap()),
        None
    );
    assert_eq!(
        remote_target(&Url::parse("https://tauri.localhost/index.html").unwrap()),
        None
    );
    // Nor is the platform's own error page a place to come back to.
    assert_eq!(remote_target(&Url::parse("about:blank").unwrap()), None);
    assert_eq!(
        remote_target(&Url::parse("chrome-error://chromewebdata/").unwrap()),
        None
    );
}

#[test]
fn a_hub_and_the_dev_loopback_are_targets() {
    for raw in [
        "https://panaderia.a.erplora.com/?shell=1",
        "https://erplora.com/onboarding",
        "http://127.0.0.1:5173/",
    ] {
        let url = Url::parse(raw).unwrap();
        assert_eq!(
            remote_target(&url).as_ref().map(Url::as_str),
            Some(raw),
            "{raw} should be watched as a target"
        );
    }
}

#[test]
fn the_bundled_page_url_is_the_one_tauri_serves() {
    // Mirrors `AppManager::tauri_protocol_url` (tauri 2.11.5). If tauri ever changes where it
    // serves `frontendDist` from, this is the line that has to change with it — and this is
    // the test that says so instead of the offline page silently never appearing.
    let url = bundled_page_url().expect("the bundled page URL literal must parse");
    if cfg!(windows) || cfg!(target_os = "android") {
        assert_eq!(url.as_str(), "http://tauri.localhost/index.html");
    } else {
        assert_eq!(url.as_str(), "tauri://localhost/index.html");
    }
    // Whatever the platform, the guard must never mistake it for a place to come back to.
    assert_eq!(remote_target(&url), None);
}

// ── The state the guard keeps ────────────────────────────────────────────────────────────────

#[test]
fn a_fresh_navigation_clears_the_strikes_and_the_offline_screen() {
    let nav = ShellNav::new(Url::parse("https://a.erplora.com/").unwrap());
    assert_eq!(nav.record(Reachability::Offline).0, None);
    assert_eq!(nav.record(Reachability::Offline).0, Some(ShellScreen::Offline));
    assert_eq!(nav.screen(), ShellScreen::Offline);

    nav.set_target(Url::parse("https://b.erplora.com/?shell=1").unwrap());
    assert_eq!(nav.screen(), ShellScreen::Target);
    assert_eq!(nav.target().as_str(), "https://b.erplora.com/?shell=1");
    // …and the two strikes are gone, so the new page gets its own chance.
    assert_eq!(nav.record(Reachability::Offline).0, None);
}

#[test]
fn a_target_probed_while_the_network_was_down_is_loaded_again_once_it_answers() {
    // A tablet that boots into the app: the first load fails before the Wi-Fi is up, one
    // probe fails, and the next one already answers. Moving nowhere leaves the error page up.
    let nav = ShellNav::new(Url::parse("https://erplora.com/shell/").unwrap());
    assert_eq!(nav.record(Reachability::Offline).0, None);
    assert_eq!(nav.record(Reachability::Online).0, Some(ShellScreen::Target));
    // …once: the page loaded again is not loaded a third time.
    assert_eq!(nav.record(Reachability::Online).0, None);
}

#[test]
fn one_answer_wipes_the_strikes() {
    let nav = ShellNav::new(Url::parse("https://a.erplora.com/").unwrap());
    nav.record(Reachability::Offline);
    assert_eq!(nav.record(Reachability::Online).2, 0);
    // So a blip needs two NEW failures to strand the window again.
    assert_eq!(nav.record(Reachability::Offline).0, None);
}

/// Whether something asked the guard for a probe and nobody took the request yet.
fn probe_pending(nav: &ShellNav) -> bool {
    tauri::async_runtime::block_on(async {
        tokio::time::timeout(Duration::from_millis(20), nav.wake.notified())
            .await
            .is_ok()
    })
}

#[test]
fn a_page_reached_with_back_becomes_the_target() {
    // Back loads a page from the history without `on_navigation` hearing it: the guard would
    // keep watching the page the window left, and bring the window back there after an outage.
    let hub = Url::parse("https://a.erplora.com/m/sales/pos").unwrap();
    let nav = ShellNav::new(hub.clone());
    nav.set_target(Url::parse("https://erplora.com/shell/").unwrap());
    nav.landed(hub.clone());
    assert_eq!(nav.target(), hub);
}

#[test]
fn a_page_reached_with_back_drops_the_strikes_of_the_page_it_left() {
    // Measured on the Android emulator: one failed probe of the page left, Back to the hub, and
    // the second strike against the page left took the window off a hub that answered.
    let nav = ShellNav::new(Url::parse("https://b.example.test/").unwrap());
    assert_eq!(nav.record(Reachability::Offline).0, None);
    let _ = probe_pending(&nav);
    nav.landed(Url::parse("https://a.erplora.com/").unwrap());
    assert_eq!(failures_of(&nav), 0);
    assert_eq!(nav.screen(), ShellScreen::Target);
    assert!(probe_pending(&nav), "the page reached with Back is never checked");
}

#[test]
fn the_page_a_navigation_already_made_the_target_asks_for_no_second_probe() {
    let page = Url::parse("https://a.erplora.com/").unwrap();
    let nav = ShellNav::new(Url::parse("https://erplora.com/shell/").unwrap());
    nav.set_target(page.clone());
    assert!(probe_pending(&nav), "a navigation asks for its probe");
    nav.landed(page.clone());
    assert!(!probe_pending(&nav), "every page that loads would cost a second request");
    assert_eq!(nav.target(), page);
}

#[test]
fn a_page_whose_redirect_leaves_the_window_is_not_where_the_guard_brings_it_back() {
    // An allowed page answers with a redirect to a page the window does not show: that page
    // opens in the system browser and the window never leaves the one it showed.
    let help = Url::parse("https://a.erplora.com/m/help").unwrap();
    let nav = ShellNav::new(help.clone());
    nav.landed(help.clone());
    nav.set_target(Url::parse("https://erplora.com/go/elsewhere").unwrap());
    nav.stayed();
    assert_eq!(nav.target(), help);
}

#[test]
fn a_page_refused_before_the_window_moved_asks_for_no_probe() {
    let help = Url::parse("https://a.erplora.com/m/help").unwrap();
    let nav = ShellNav::new(help.clone());
    nav.landed(help.clone());
    let _ = probe_pending(&nav);
    nav.stayed();
    assert!(!probe_pending(&nav), "every page sent to the browser would cost a request");
    assert_eq!(nav.target(), help);
}

// ── …and the window actually moves ───────────────────────────────────────────────────────────

/// A real `WebviewWindow` on Tauri's mock runtime, which records `navigate()` and answers
/// `url()` with it. This is what makes the guard's decision testable as a MOVE.
fn mock_window() -> WebviewWindow<tauri::test::MockRuntime> {
    // `mock_context(noop_assets())` and NOT `generate_context!()`: that macro embeds the
    // Info.plist and the crate already expands it once in `run()`, so a second expansion is a
    // duplicate `_EMBED_INFO_PLIST` symbol and the test crate does not link. Nothing here
    // serves an asset anyway — the assertion is on where the window POINTS.
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .expect("mock app");
    tauri::WebviewWindowBuilder::new(
        &app,
        "main",
        tauri::WebviewUrl::External(Url::parse("https://panaderia.a.erplora.com/?shell=1").unwrap()),
    )
    .build()
    .expect("mock window")
}

// ── …and the LOOP actually drives it ─────────────────────────────────────────────────────────

/// Answers anything on `port` with a bare 200 for as long as it is alive: the line into the
/// bar, coming back. Dropping it stops the thread.
struct Origin {
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

fn serve(port: u16) -> Origin {
    let answering = Arc::new(std::sync::atomic::AtomicBool::new(true));
    serve_with(port, answering, Arc::new(std::sync::atomic::AtomicUsize::new(0)))
}

/// Like [`serve`], but it answers only while `answering` is set; otherwise it reads the request
/// and hangs up, which a probe counts as the network being down. `probes` counts every request.
fn serve_with(
    port: u16,
    answering: Arc<std::sync::atomic::AtomicBool>,
    probes: Arc<std::sync::atomic::AtomicUsize>,
) -> Origin {
    use std::sync::atomic::Ordering;

    let listener =
        std::net::TcpListener::bind(("127.0.0.1", port)).expect("the origin must come back up");
    listener.set_nonblocking(true).expect("nonblocking listener");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut socket, _)) => {
                    use std::io::{Read, Write};
                    probes.fetch_add(1, Ordering::SeqCst);
                    // Read the request before answering: closing on unread bytes is an RST,
                    // which reqwest reports as a transport failure — the very thing under test.
                    let _ = socket.set_nonblocking(false);
                    let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));
                    let _ = socket.read(&mut [0u8; 1024]);
                    if answering.load(Ordering::SeqCst) {
                        let _ = socket.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n");
                        let _ = socket.flush();
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    });
    Origin { stop }
}

/// A loopback port nobody listens on: every connect to it is REFUSED at once, so the network being
/// down costs no `PROBE_TIMEOUT`, and serving it later is the line coming back.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind")
        .local_addr()
        .expect("addr")
        .port()
}

/// Where the window points, polled until it is `expected` or the deadline runs out.
fn wait_for_window<R: Runtime>(window: &WebviewWindow<R>, expected: &Url, whose_fault: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        if window.url().map(|at| at == *expected).unwrap_or(false) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!(
        "the window is still on {:?} instead of {expected}: {whose_fault}",
        window.url().map(|at| at.to_string())
    );
}

#[test]
fn the_guard_takes_the_window_off_a_dead_origin_by_itself_and_brings_it_back_by_itself() {
    // Every assertion above is on a pure function, and they all stay green when the loop asks
    // them the wrong question and then sleeps forever. The loop is the seam that rots silently,
    // so it is the seam that has to be driven — against a real socket, because "the network
    // came back and nobody reloaded anything" cannot be asserted against a mock.
    let port = free_port();
    let target = Url::parse(&format!("http://127.0.0.1:{port}/pos/tickets?shell=1"))
        .expect("target url");

    let window = mock_window();
    let nav = Arc::new(ShellNav::new(target.clone()));
    spawn_connectivity_guard(window.clone(), nav.clone());

    // The line is down. Nobody touches anything: the guard has to notice on its own.
    wait_for_window(
        &window,
        &bundled_page_url().expect("bundled page url"),
        "the guard never moved the window to ERPlora's own offline page, so the till is \
         looking at the platform's error screen — blank on macOS, grey on Android — with no \
         way out",
    );

    // The line is back. Still nobody touches anything.
    let _origin = serve(port);
    wait_for_window(
        &window,
        &target,
        "the window never returned to the hub once the network answered again: somebody has \
         to reload an app that has no reload button",
    );
    assert_eq!(nav.screen(), ShellScreen::Target);
}

#[test]
fn a_window_that_starts_before_the_network_is_loaded_again_when_the_network_comes_up() {
    // A tablet that starts in the app: the first load fails before the Wi-Fi is up, and the
    // Wi-Fi answers within seconds — before two probes could fail. The guard must not take the
    // answer as "all fine" and go to sleep on the platform's error page.
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let port = free_port();
    let target = Url::parse(&format!("http://127.0.0.1:{port}/shell/")).expect("target url");
    // The network is down: every probe reaches the origin and gets no answer.
    let answering = Arc::new(AtomicBool::new(false));
    let probes = Arc::new(AtomicUsize::new(0));
    let _origin = serve_with(port, answering.clone(), probes.clone());

    let window = mock_window();
    // What the failed load left in the window: Android keeps the URL and paints its error page
    // over it; this stands for that page.
    let failed_load = Url::parse("chrome-error://chromewebdata/").expect("error page url");
    window.navigate(failed_load).expect("navigate");
    let nav = Arc::new(ShellNav::new(target.clone()));
    spawn_connectivity_guard(window.clone(), nav.clone());

    // The outage has to be seen while it lasts: a guard that waits before its first probe
    // finds the Wi-Fi already up and never learns the load failed.
    let started = std::time::Instant::now();
    while probes.load(Ordering::SeqCst) == 0 {
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "the guard did not probe at start: a network back within its wait leaves the \
             failed load on screen"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    while failures_of(&nav) == 0 {
        assert!(started.elapsed() < Duration::from_secs(10), "the failed probe was never counted");
        std::thread::sleep(Duration::from_millis(20));
    }

    answering.store(true, Ordering::SeqCst);
    wait_for_window(
        &window,
        &target,
        "the network came up right after the start and the window stayed on the failed load",
    );
}

#[test]
fn a_dead_target_leaves_the_window_on_the_bundled_page_and_a_live_one_brings_it_back() {
    // The symptom (window stuck on the platform's error page) and the fix (our page, then
    // back on its own) as a pair.
    let window = mock_window();
    let target = Url::parse("https://panaderia.a.erplora.com/?shell=1").unwrap();
    let nav = ShellNav::new(target.clone());

    // One failure is not enough to move anybody.
    let (moving, _target_now, _) = nav.record(Reachability::Offline);
    assert_eq!(moving, None);
    assert_eq!(window.url().unwrap().as_str(), target.as_str());

    // The second one is.
    let (moving, target_now, _) = nav.record(Reachability::Offline);
    show(&window, moving.expect("the window must leave a dead target"), &target_now)
        .expect("navigate");
    assert_eq!(
        window.url().unwrap().as_str(),
        bundled_page_url().expect("bundled page url").as_str(),
        "the window did not end up on ERPlora's own offline page: the till is left on the \
         blank macOS window or the grey Android error page"
    );

    // Network back: nobody reloads anything.
    let (moving, target_now, _) = nav.record(Reachability::Online);
    show(&window, moving.expect("the window must return to the target"), &target_now)
        .expect("navigate");
    assert_eq!(
        window.url().unwrap().as_str(),
        target.as_str(),
        "the window never came back to the hub on its own"
    );
}

// ── The offline page the guard did not put up ────────────────────────────────────────────────

#[test]
fn the_offline_page_reached_with_back_is_left_by_itself_once_the_network_answers() {
    // The offline page stays in the window's history after the guard brings the window back to its
    // page. Back on a page that does not take it (erplora.com's sign-in) walks the window onto it
    // with the network fine, and nobody navigated: the guard, asleep with no timer, never learns.
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let port = free_port();
    let target = Url::parse(&format!("http://127.0.0.1:{port}/account/login/")).expect("target url");
    let probes = Arc::new(AtomicUsize::new(0));
    let _origin = serve_with(port, Arc::new(AtomicBool::new(true)), probes.clone());
    let window = mock_window();
    window.navigate(target.clone()).expect("navigate");
    let nav = Arc::new(ShellNav::new(target.clone()));
    spawn_connectivity_guard(window.clone(), nav.clone());

    // The check at start answers, and the guard goes to sleep with the window on its page.
    let started = std::time::Instant::now();
    while probes.load(Ordering::SeqCst) == 0 {
        assert!(started.elapsed() < Duration::from_secs(10), "the guard did not probe at start");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(300));

    let offline = bundled_page_url().expect("bundled page url");
    window.navigate(offline.clone()).expect("navigate");
    nav.page_loaded(&offline);
    wait_for_window(
        &window,
        &target,
        "Back left the window on the offline page with the network up: «Try again» and the \
         guard both answer that all is fine, and only killing the app brings the till back",
    );
}

#[test]
fn try_again_takes_the_window_back_whenever_the_network_answers() {
    // Only the offline page can call «Try again» (`capabilities/degraded.json`), so the window is on
    // it whatever the guard remembers. Deciding from what it remembers answered «online» and left
    // the window there, with «Checking the connection…» on screen for good.
    let port = free_port();
    let target = Url::parse(&format!("http://127.0.0.1:{port}/account/login/")).expect("target url");
    let _origin = serve(port);
    let window = mock_window();
    window.navigate(bundled_page_url().expect("bundled page url")).expect("navigate");
    let nav = ShellNav::new(target.clone());

    let answer = tauri::async_runtime::block_on(retry(&window, &nav));

    assert_eq!(answer, Reachability::Online);
    assert_eq!(
        window.url().expect("url"),
        target,
        "the network answered and «Try again» left the window on the offline page"
    );
}

#[test]
fn the_offline_page_the_guard_put_up_asks_for_no_extra_probe() {
    // The guard already polls with backoff while its own offline page is up; its load finishing
    // must not cut that wait short with a request on every outage.
    let nav = ShellNav::new(Url::parse("https://a.erplora.com/").unwrap());
    nav.record(Reachability::Offline);
    assert_eq!(nav.record(Reachability::Offline).0, Some(ShellScreen::Offline));
    let _ = probe_pending(&nav);
    nav.page_loaded(&bundled_page_url().expect("bundled page url"));
    assert!(!probe_pending(&nav), "every outage would cost an extra request");
}

// ── What the guard leaves in the log ─────────────────────────────────────────────────────────

/// Every record logged while the tests run, as (level, message).
static LOGGED: Mutex<Vec<(log::Level, String)>> = Mutex::new(Vec::new());

struct CapturedLog;

impl log::Log for CapturedLog {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        LOGGED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((record.level(), record.args().to_string()));
    }

    fn flush(&self) {}
}

fn capture_logs() {
    static CAPTURED: CapturedLog = CapturedLog;
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        if log::set_logger(&CAPTURED).is_ok() {
            log::set_max_level(log::LevelFilter::Trace);
        }
    });
}

#[test]
fn a_probe_that_cannot_reach_the_origin_logs_what_the_system_said() {
    // «error sending request for url (…)» is all reqwest's own message says. What the network
    // answered — the name did not resolve, the connection was refused, nothing came back in time —
    // is further down its chain of causes, and it is the one line that says why a till went offline.
    capture_logs();
    let target = Url::parse(&format!("http://127.0.0.1:{}/", free_port())).expect("target url");

    let probed = tauri::async_runtime::block_on(probe(&target));

    assert_eq!(probed, Reachability::Offline);
    let error = tauri::async_runtime::block_on(reqwest::Client::new().head(target.as_str()).send())
        .expect_err("nothing listens on the port");
    let mut cause: &dyn std::error::Error = &error;
    while let Some(deeper) = cause.source() {
        cause = deeper;
    }
    let cause = cause.to_string();
    let logged = LOGGED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    assert!(
        logged.iter().any(|(level, line)| *level == log::Level::Warn
            && line.contains(target.as_str())
            && line.contains(&cause)),
        "no warning names {target} with what the system said ({cause}): {logged:?}"
    );
}
