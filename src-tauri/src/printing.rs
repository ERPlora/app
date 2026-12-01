//! Printing on the hardware: a document, a test page or the cash drawer's kick, to a network,
//! Bluetooth or USB printer.

use erplora_peripherals::print_target::{self, PrintTarget};
use erplora_peripherals::drawer;
use erplora_peripherals::escpos::{self, DocumentType, PrintProfile};
use erplora_peripherals::queue::PrintQueue;

use crate::hardware::{HardwareError, PeripheralsState};

/// Sends already-rendered bytes to a bonded SPP printer through the Android plugin.
///
/// Direct, not queued: the `PrintQueue` is the NETWORK path (its jobs carry a socket target).
/// Bluetooth gets the simple failure mode on purpose — the error comes straight back to the caller
/// (the print host reports `failed`), instead of retrying against a printer whose only health
/// signal IS the connect.
fn bluetooth_send(
    app: &tauri::AppHandle,
    mac: &str,
    payload: &[u8],
) -> Result<(), HardwareError> {
    use tauri_plugin_erplora_android::ErploraAndroidExt;
    app.erplora_android()
        .bluetooth_print(mac, payload)
        .map_err(|e| bluetooth_error(e.to_string()))
}

/// A Bluetooth send the plugin refused, as the page reads it: Android's missing permission is its
/// own answer (the person allows it in the settings; the printer is fine), anything else is a
/// printer that did not answer.
fn bluetooth_error(message: String) -> HardwareError {
    if message.contains(tauri_plugin_erplora_android::BLUETOOTH_PERMISSION_DENIED) {
        HardwareError::BluetoothPermissionDenied(message)
    } else {
        HardwareError::from(erplora_peripherals::PeripheralError::Unreachable(message))
    }
}

/// Sends already-rendered bytes to the printer behind an OS print queue.
///
/// Direct, not queued — the same shape as `bluetooth_send`, and the reasoning is in
/// `erplora_peripherals::usb::send_raw`: [`PrintQueue`] is the NETWORK path, its jobs carry a
/// socket target, and widening it is a real change to the one piece of the print chain that
/// already works. The failure stays visible: the error comes back to the caller and the print host
/// reports the job `failed`.
#[cfg(not(target_os = "android"))]
fn usb_send(target: &print_target::UsbTarget, payload: &[u8]) -> Result<(), HardwareError> {
    erplora_peripherals::usb::send_raw(&erplora_peripherals::usb::cups::SystemCups, target, payload)?;
    Ok(())
}

/// Android has no OS print queue to hand bytes to, and USB Host there is left out on purpose: the
/// Bluetooth SPP transport already covers the cheap printer on a tablet.
///
/// This says so instead of quietly doing nothing. A hub configured on the desktop till and then
/// opened on a tablet keeps the same `printer_id`, so this IS reachable — and a ticket that
/// vanishes without a word is exactly the failure mode the print chain keeps being bitten by.
#[cfg(target_os = "android")]
fn usb_send(target: &print_target::UsbTarget, _payload: &[u8]) -> Result<(), HardwareError> {
    Err(HardwareError::from(
        erplora_peripherals::PeripheralError::Unreachable(format!(
            "`usb:{}` is a printer on a desktop till's print queue; this device cannot reach it \
             (use a network or a bonded Bluetooth printer here)",
            target.queue
        )),
    ))
}

/// The transport `printer_id` names, with a network printer at the address it has now: the hub
/// keeps the one it had when it was added, and DHCP may have moved it since.
fn resolve(state: &PeripheralsState, printer_id: &str) -> Result<PrintTarget, HardwareError> {
    Ok(match print_target::parse_print_target(printer_id)? {
        PrintTarget::Network(named) => {
            let current = state.registry.current_target(named.clone());
            if current != named {
                eprintln!("peripherals: {printer_id} is now at {}", current.socket_addr());
            }
            PrintTarget::Network(current)
        }
        other => other,
    })
}

/// Sends a document to a network printer and answers with what happened to the paper: `Ok` once
/// the printer took it, the unreachable error when it never reached the printer, and the
/// «outcome unknown» one when the connection broke with part of it sent. Answering on a hand-over
/// instead would let a switched-off printer lose the ticket with nobody told.
async fn print_to_network(
    queue: &PrintQueue,
    target: &print_target::NetworkTarget,
    payload: &[u8],
    job_id: Option<&str>,
) -> Result<(), HardwareError> {
    let printed = queue.print(target, payload).await;
    match &printed {
        Ok(()) => eprintln!("peripherals: print job completed ({job_id:?})"),
        Err(e) => eprintln!("peripherals: print job failed ({job_id:?}): {e}"),
    }
    Ok(printed?)
}

/// The bytes of a document on this printer's paper. Its profile is optional (a hub that predates
/// it sends none, and the paper stays as it always was); a profile with a value this app does not
/// know is refused like any other bad payload.
fn document_bytes(
    document_type: &str,
    data: &serde_json::Value,
    profile: Option<serde_json::Value>,
) -> Result<Vec<u8>, HardwareError> {
    let doc = DocumentType::parse(document_type).ok_or_else(|| {
        HardwareError::from(erplora_peripherals::PeripheralError::UnknownDocumentType(
            document_type.to_string(),
        ))
    })?;
    let profile = PrintProfile::from_json(profile)?;
    Ok(escpos::render_document_with(doc, data, profile.as_ref())?.bytes)
}

/// The test page, or with a profile the diagnostic ticket that shows what that profile prints.
fn test_page_bytes(
    printer_id: &str,
    data: Option<serde_json::Value>,
    profile: Option<serde_json::Value>,
) -> Result<Vec<u8>, HardwareError> {
    // An `erplora-app` newer than the module that calls it gets `None` here — and the renderer
    // reads an empty document exactly as it reads a missing field, so the sheet still prints.
    let data = data.unwrap_or_else(|| serde_json::json!({}));
    let profile = PrintProfile::from_json(profile)?;
    Ok(escpos::render_test_page_with(printer_id, &data, profile.as_ref())?.bytes)
}

/// `erplora_print` — renders the ESC/POS document and sends it (same command as the bridge's
/// `Command::Print`): through the [`PrintQueue`] and its retries for a network printer, directly
/// for a Bluetooth or USB one. Every failure, a bad printer_id or payload included, comes back to
/// the caller.
///
/// **An unknown `document_type` is refused, not printed as `Generic`**. This is the end of the
/// chain: the queue in the hub already checks the vocabulary, but a document that got past it —
/// a job written by hand, a producer talking straight to this command — would otherwise reach the
/// paper as a nameless key/value dump, and a kitchen order that comes out wrong is only discovered
/// when the plate is missing. Failing here turns that into a `failed` the print host reports.
///
/// ⚠️ `async` is load-bearing: the bluetooth arm crosses into Kotlin through
/// `run_mobile_plugin`, which dispatches onto Android's main looper and BLOCKS for the answer — a
/// plain command runs on that very thread and the till would hang on the press that prints. And the
/// network arm awaits the paper, retries included, which only an async command can do.
#[tauri::command]
pub(crate) async fn erplora_print(
    app: tauri::AppHandle,
    state: tauri::State<'_, PeripheralsState>,
    printer_id: String,
    document_type: String,
    data: serde_json::Value,
    job_id: Option<String>,
    profile: Option<serde_json::Value>,
) -> Result<(), HardwareError> {
    let target = resolve(&state, &printer_id)?;
    let payload = document_bytes(&document_type, &data, profile)?;
    match target {
        PrintTarget::Network(target) => {
            print_to_network(&state.queue, &target, &payload, job_id.as_deref()).await?;
        }
        PrintTarget::Bluetooth(bt) => bluetooth_send(&app, &bt.mac, &payload)?,
        PrintTarget::Usb(usb) => usb_send(&usb, &payload)?,
    }
    Ok(())
}

/// `erplora_test_print` — prints a test page on the given printer (over SPP when it is Bluetooth);
/// with the printer's profile, the diagnostic ticket.
/// `async` for the same reasons as `erplora_print`: «Probar» on a switched-off network printer
/// says it did not print.
#[tauri::command]
pub(crate) async fn erplora_test_print(
    app: tauri::AppHandle,
    state: tauri::State<'_, PeripheralsState>,
    printer_id: String,
    data: Option<serde_json::Value>,
    profile: Option<serde_json::Value>,
) -> Result<(), HardwareError> {
    let target = resolve(&state, &printer_id)?;
    let payload = test_page_bytes(&printer_id, data, profile)?;
    match target {
        PrintTarget::Network(target) => {
            print_to_network(&state.queue, &target, &payload, None).await?;
        }
        PrintTarget::Bluetooth(bt) => bluetooth_send(&app, &bt.mac, &payload)?,
        PrintTarget::Usb(usb) => usb_send(&usb, &payload)?,
    }
    Ok(())
}

/// `erplora_open_drawer` — opens the cash drawer with an ESC/POS kick over the printer's socket, in
/// that printer's turn so it never lands inside a ticket being printed (or over the SPP transport
/// when the printer is Bluetooth: the kick is ESC/POS bytes like any other document).
#[tauri::command]
pub(crate) async fn erplora_open_drawer(
    app: tauri::AppHandle,
    state: tauri::State<'_, PeripheralsState>,
    printer_id: String,
    pin: Option<u8>,
) -> Result<(), HardwareError> {
    match resolve(&state, &printer_id)? {
        PrintTarget::Network(target) => {
            drawer::open_drawer(&state.queue, &target, pin.unwrap_or(2)).await?;
        }
        PrintTarget::Bluetooth(bt) => {
            bluetooth_send(&app, &bt.mac, drawer::kick_command(pin.unwrap_or(2)))?;
        }
        // The kick is ESC/POS like any other document, so it rides the same raw queue.
        PrintTarget::Usb(usb) => {
            usb_send(&usb, drawer::kick_command(pin.unwrap_or(2)))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use erplora_peripherals::queue::RetryPolicy;
    use erplora_peripherals::registry::DeviceRegistry;

    // ── A ticket that does not come out is an error for whoever printed it ──────────────────────
    //
    // Answering `Ok` as soon as the bytes are in the in-memory queue would leave the till hearing
    // nothing with the printer switched off, and the device draining the hub's queue confirming
    // «printed». The network arm waits for the paper, retries included.

    fn state(name: &str) -> PeripheralsState {
        let registry = DeviceRegistry::load(crate::test_support::tempdir().join(name).join("devices.json"));
        let policy = RetryPolicy { max_attempts: 1, backoff_ms: 0, connect_timeout_ms: 500, write_timeout_ms: 500 };
        PeripheralsState { registry: std::sync::Arc::new(registry), queue: PrintQueue::new(policy) }
    }

    #[test]
    fn a_switched_off_network_printer_is_an_error_for_whoever_printed() {
        // A port nobody listens on any more: a printer that is off.
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a free port");
            listener.local_addr().expect("its address").port()
        };
        let target = print_target::NetworkTarget { host: "127.0.0.1".into(), port };

        let printed = tauri::async_runtime::block_on(print_to_network(
            &state("switched-off").queue,
            &target,
            b"ticket",
            Some("sale-1"),
        ));

        let err = printed.expect_err("a ticket that never reached the printer is not printed");
        assert_eq!(err.code(), "printer_unreachable", "got {err:?}");
    }

    // ── A printer DHCP moved is reached where it is now ───────────────────────────────────────

    #[test]
    fn a_job_for_a_printer_that_moved_goes_to_where_it_is_now() {
        let state = state("moved");
        state.registry.register(Some("AA:BB:CC:00:00:01"), "10.0.0.20", 9100, "Bar", "network").unwrap();
        state.registry.update_ip("AA:BB:CC:00:00:01", "10.0.0.31").unwrap();

        let resolved = resolve(&state, "network:10.0.0.20:9100").expect("a valid printer id");

        assert_eq!(
            resolved,
            PrintTarget::Network(print_target::NetworkTarget { host: "10.0.0.31".into(), port: 9100 })
        );
    }

    #[test]
    fn a_printer_the_registry_does_not_know_is_reached_as_the_hub_names_it() {
        let state = state("unknown");
        for printer_id in ["network:10.0.0.20:9100", "bluetooth:AA:BB:CC:00:00:01", "usb:Star_TSP143"] {
            assert_eq!(
                resolve(&state, printer_id).expect("a valid printer id"),
                print_target::parse_print_target(printer_id).unwrap()
            );
        }
        assert_eq!(resolve(&state, "nowhere").expect_err("refused").code(), "invalid_printer_address");
    }

    #[test]
    fn a_bluetooth_failure_says_whether_the_permission_is_missing() {
        // What Tauri makes of the plugin's `invoke.reject(message, code)`: «[code] - message».
        let denied = bluetooth_error(format!(
            "[{}] - bluetooth permission denied: need BLUETOOTH_CONNECT",
            tauri_plugin_erplora_android::BLUETOOTH_PERMISSION_DENIED
        ));
        assert_eq!(denied.code(), "bluetooth_permission_denied");
        let silent = bluetooth_error("read failed, socket might closed or timeout".into());
        assert_eq!(silent.code(), "printer_unreachable");
    }

    // ── The printer's profile reaches the paper; without one the paper does not move ──────────

    fn text_profile() -> serde_json::Value {
        serde_json::json!({
            "paperWidth": 80, "printMode": "text", "graphicCommand": "raster",
            "encoding": "cp858", "codeTable": 19, "autoCut": true,
        })
    }

    #[test]
    fn a_document_without_a_profile_prints_as_it_always_did() {
        let data = serde_json::json!({ "title": "Nota" });
        let bytes = document_bytes("generic", &data, None).expect("printed");
        assert_eq!(bytes, escpos::render_document(DocumentType::Generic, &data).unwrap());
    }

    #[test]
    fn a_document_with_a_profile_prints_on_that_profile() {
        let data = serde_json::json!({ "title": "Nota 12 €" });
        let bytes = document_bytes("generic", &data, Some(text_profile())).expect("printed");
        assert_eq!(&bytes[..7], &[0x1b, 0x40, 0x1c, 0x2e, 0x1b, 0x74, 19]);
        assert!(bytes.contains(&0xD5), "the euro of cp858");
    }

    #[test]
    fn the_test_print_with_a_profile_is_the_diagnostic_ticket() {
        let legacy = test_page_bytes("network:10.0.0.9:9100", None, None).expect("printed");
        assert!(legacy.starts_with(&[0x1b, 0x61]), "the test page as always: no reset first");
        let diagnostic = test_page_bytes("network:10.0.0.9:9100", None, Some(text_profile())).expect("printed");
        assert_eq!(&diagnostic[..7], &[0x1b, 0x40, 0x1c, 0x2e, 0x1b, 0x74, 19]);
        assert!(diagnostic.windows(5).any(|w| w == b"cp858"), "it names its profile");
    }

    #[test]
    fn the_test_print_with_an_encoding_probe_is_the_probe_ticket() {
        let probe = |encoding: &str| {
            Some(serde_json::json!({ "locale": "en",
                "encoding_probe": [{ "label": "A", "encoding": encoding, "code_table": 16 }] }))
        };
        let bytes = test_page_bytes("network:10.0.0.9:9100", probe("cp1252"), Some(text_profile())).expect("printed");
        assert!(bytes.starts_with(&[0x1b, 0x40, 0x1c, 0x2e]));
        assert!(bytes.windows(4).any(|w| w == [0x1b, 0x74, 16, 0x1b]), "the candidate's table");
        assert!(!bytes.windows(5).any(|w| w == b"cp858"), "not the diagnostic ticket");
        let refused = test_page_bytes("network:10.0.0.9:9100", probe("latin9"), None);
        assert_eq!(refused.expect_err("refused").code(), "invalid_payload");
    }

    #[test]
    fn a_profile_with_an_unknown_value_is_refused_before_printing() {
        let mut profile = text_profile();
        profile["printMode"] = serde_json::json!("pdf");
        for refused in [
            document_bytes("generic", &serde_json::json!({}), Some(profile.clone())),
            test_page_bytes("network:10.0.0.9:9100", None, Some(profile.clone())),
        ] {
            assert_eq!(refused.expect_err("refused").code(), "invalid_payload");
        }
    }

    #[test]
    fn every_network_print_waits_for_the_paper() {
        // `erplora_print` and `erplora_test_print` («Probar») both go through `print_to_network`;
        // a hand-over that answers on the enqueue would report a print before the paper is out.
        let source = include_str!("printing.rs");
        let shell = source.split("\n#[cfg(test)]\nmod tests").next().unwrap_or_default();
        assert_eq!(shell.matches("print_to_network(&state.queue").count(), 2, "print and test print");
        assert_eq!(
            shell.matches("resolve(&state, &printer_id)").count(),
            3,
            "print, test print and the drawer reach a moved printer where it is now"
        );
    }
}
