//! Smoke test against REAL hardware. `#[ignore]` on purpose: it needs a powered printer on the LAN,
//! so it cannot run in CI — it is run by hand when there is one at hand.
//!
//! ```bash
//! cargo test -p erplora-peripherals --test hardware_smoke -- --ignored --nocapture
//! ```
//!
//! It exists because the Android emulator cannot do **discovery**, and it pays to be precise about
//! why — measured against a real thermal printer at `192.168.100.196:9100`:
//!
//!  - **Getting out DOES work.** The emulator's NAT routes the outgoing TCP connection through the
//!    host, so a LAN IP is reachable from `10.0.2.15`: `nc -w 3 -z 192.168.100.196 9100` → OK. So
//!    **printing by IP to an already known printer works in the emulator**.
//!  - **Finding it does NOT.** The /24 sweep takes its prefix from the local IP, which there is
//!    `10.0.2` — it sweeps the emulator's network, not the real LAN. And mDNS is multicast, which
//!    the NAT does not cross.
//!
//! So the emulator is good for the print path but not for discovery, and the only way to verify
//! THAT is a real printer at hand.
//!
//! It uses paper: `smoke_prints_a_test_page` only prints when asked with `ERPLORA_SMOKE_PRINT=1`,
//! so the printer can be looked for without leaving tickets on the floor.

use erplora_peripherals::discovery::setup::{
    find_printers_to_set_up, set_up_network_printer, Brand,
};
use erplora_peripherals::discovery::{announced_printers, discover_printers, LocalNetworkAccess};
use erplora_peripherals::print_target::parse_printer_id;
use erplora_peripherals::escpos::render_test_page;
use erplora_peripherals::queue::{PrintQueue, RetryPolicy};
use erplora_peripherals::registry::mac::normalize_mac;
use erplora_peripherals::registry::DeviceRegistry;

/// Registry in a temp dir: the smoke test must not overwrite the machine's real `devices.json`.
/// `name` makes it unique per test, since the tests share a process.
fn temp_registry(name: &str) -> DeviceRegistry {
    let dir = std::env::temp_dir().join(format!("erplora-smoke-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the temp dir");
    DeviceRegistry::load(dir.join("devices.json"))
}

#[tokio::test]
#[ignore = "needs a powered network printer on the LAN"]
async fn smoke_discovers_the_lan_printer() {
    let registry = temp_registry("discover");

    // With a printer at hand the permission is granted by definition; if it were not, the outcome
    // would say so instead of returning an empty list.
    let found = discover_printers(&registry, LocalNetworkAccess::Granted)
        .await
        .expect("discovery must not fail")
        .scanned_printers()
        .expect("with the permission granted the scan DOES run")
        .to_vec();

    for p in &found {
        println!("  · {} — {} [{}] {}mm", p.id, p.name, p.category, p.paper_width);
    }
    assert!(
        !found.is_empty(),
        "no printer on the LAN. Mind: zero is NOT a bug in the code — a firewall, a VLAN \
         or a printer that is off give exactly this result, with no exception."
    );

    // The id IS the contract with the frontend and with `devices.json`: if it stops being
    // parseable, roles (kitchen/bar/till) can no longer be assigned.
    for p in &found {
        parse_printer_id(&p.id).unwrap_or_else(|e| panic!("unparseable id {}: {e}", p.id));
    }
}

#[tokio::test]
#[ignore = "needs a powered network printer on the LAN"]
async fn smoke_discovery_registers_the_devices() {
    // If discovery does not register, `devices.json` stays empty, `erplora_get_devices` returns []
    // and roles CANNOT be assigned — the printing module is useless and not a single error says
    // why.
    let registry = temp_registry("register");

    let found = discover_printers(&registry, LocalNetworkAccess::Granted)
        .await
        .expect("discovery")
        .scanned_printers()
        .expect("with the permission granted the scan DOES run")
        .to_vec();
    assert!(!found.is_empty(), "without a printer the registry cannot be checked");

    let registered = registry.get_all();
    assert!(
        !registered.is_empty(),
        "discovered {} printer(s) but registered 0: roles could not be assigned",
        found.len()
    );
    for d in &registered {
        println!("  · key={} mac={:?} ip={}", d.key, d.mac, d.ip);
        assert!(!d.key.is_empty(), "a device without a key cannot be addressed");
    }
}

#[tokio::test]
#[ignore = "needs a powered printer with a Zywell network module (Iggual) on the LAN"]
async fn smoke_the_lan_printer_says_its_mac() {
    // What gives a printer its identity where ARP cannot (Android): if it stops answering, a
    // printer the router moves is lost on the tablet.
    let announced = announced_printers().await;

    for p in &announced {
        println!("  · {} at {}", p.mac, p.ip);
    }
    assert!(!announced.is_empty(), "no printer answered its maker's broadcast");
}

#[tokio::test]
#[ignore = "CHANGES A PRINTER'S NETWORK SETTINGS: needs ERPLORA_SMOKE_AUTOMATIC_MAC=<its MAC>"]
async fn smoke_sets_up_the_printer_straight_out_of_the_box() {
    // Put the printer at a fixed address first (its factory one, 192.168.1.100, is the case that
    // matters). It is found there, restarts and comes back with the address the router gives it,
    // registered by its MAC.
    let Ok(mac) = std::env::var("ERPLORA_SMOKE_AUTOMATIC_MAC") else {
        println!("skipped: export ERPLORA_SMOKE_AUTOMATIC_MAC=<MAC> to change a printer's network");
        return;
    };
    let mac = normalize_mac(&mac);
    let found = find_printers_to_set_up(Brand::Iggual, LocalNetworkAccess::Granted)
        .await
        .expect("the question must leave the device");
    for p in &found {
        println!("  · found {} at {} (automatic: {})", p.mac, p.ip, p.automatic);
    }
    assert!(found.iter().any(|p| p.mac == mac), "{mac} did not answer");
    let registry = temp_registry("set-up");
    let started = std::time::Instant::now();

    let printer = set_up_network_printer(&registry, Brand::Iggual, &mac)
        .await
        .expect("the printer must come back in automatic");

    println!("  · {} back as {} after {:?}", mac, printer.id, started.elapsed());
    let device = registry.get(&mac).expect("registered by its MAC");
    assert_eq!(printer.id, format!("network:{}:{}", device.ip, device.port));
    let printing_port = (device.ip.as_str(), device.port);
    let connected = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        tokio::net::TcpStream::connect(printing_port),
    )
    .await;
    assert!(matches!(connected, Ok(Ok(_))), "it does not take print jobs at its new address");
}

#[tokio::test]
#[ignore = "PRINTS ON PAPER: needs ERPLORA_SMOKE_PRINT=1"]
async fn smoke_prints_a_test_page() {
    if std::env::var("ERPLORA_SMOKE_PRINT").ok().as_deref() != Some("1") {
        println!("skipped: export ERPLORA_SMOKE_PRINT=1 to use real paper");
        return;
    }
    let registry = temp_registry("print");
    let found = discover_printers(&registry, LocalNetworkAccess::Granted)
        .await
        .expect("discovery")
        .scanned_printers()
        .expect("with the permission granted the scan DOES run")
        .to_vec();
    let target_printer = found
        .iter()
        // An office A4 printer listens on 9100 too but speaks PCL/PostScript: sending it ESC/POS
        // spits out pages of garbage. Only what has NOT been identified as A4 is printed to.
        .find(|p| p.category != "a4")
        .expect("no thermal printer found");

    println!("printing to {} ({})", target_printer.id, target_printer.name);
    let target = parse_printer_id(&target_printer.id).expect("parseable id");
    let bytes = render_test_page(&target_printer.id, &serde_json::json!({}));
    // Through the SAME path as the installable app: `erplora_print` prints through the `PrintQueue`.
    PrintQueue::new(RetryPolicy::default())
        .print(&target, &bytes)
        .await
        .expect("the print job must reach the printer");
    println!("sent {} bytes of ESC/POS", bytes.len());
}
