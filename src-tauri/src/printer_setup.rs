//! Setting up a network printer straight out of the box, from the printers screen: which brands
//! the app can set up, which printers of a brand answer (even at their factory address, on another
//! network), and switching the one the person picks to take its address from the router, so it is
//! registered ready for its role. A printer that broadcasts a WiFi of its own is given the shop's
//! WiFi instead, from the device, which joins the printer's network for a moment.

use erplora_peripherals::discovery::access_point::{AccessPointPlan, PrinterVisit};
use erplora_peripherals::discovery::setup::{
    self, Brand, BrandInfo, PrinterNetwork, PrinterToSetUp, SetupStep, ShopWifi,
};
use erplora_peripherals::protocol::PrinterInfo;
use erplora_peripherals::PeripheralError;
use serde::{Deserialize, Serialize};
use tauri_plugin_erplora_android::ErploraAndroidExt;

use crate::hardware::{HardwareError, PeripheralsState};
use crate::printer_discovery::{shell_local_network_access, LOCAL_NETWORK};

/// `erplora_printer_setup_brands` — the brands the app can set up: the only ones the screen
/// offers. A printer that broadcasts a WiFi of its own only where the device can join that WiFi.
#[tauri::command]
pub(crate) async fn erplora_printer_setup_brands<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Vec<BrandInfo> {
    let joins = app.erplora_android().joins_printer_networks().unwrap_or_else(|e| {
        log::warn!("shell: could not tell whether this device joins a printer's network ({e})");
        false
    });
    setup::brands(joins)
}

/// The WiFi the device is on: `{ ssid }`, `null` when the system does not say it.
#[derive(Debug, Serialize)]
pub(crate) struct CurrentWifi {
    ssid: Option<String>,
}

/// `erplora_current_wifi` — the WiFi the device is on, to fill in the shop's WiFi. On Android the
/// system names it only to an app allowed the device's location, which is asked for when missing;
/// refused, or off Android, `{ ssid: null }`. Off the async workers: it waits for the person.
#[tauri::command]
pub(crate) async fn erplora_current_wifi<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> CurrentWifi {
    let read = tauri::async_runtime::spawn_blocking(move || app.erplora_android().current_wifi()).await;
    let ssid = read.map_err(|e| e.to_string()).and_then(|read| read.map_err(|e| e.to_string())).unwrap_or_else(|e| {
        log::warn!("shell: could not read the WiFi the device is on ({e})");
        None
    });
    CurrentWifi { ssid }
}

/// What the person reads off the printer's configuration sheet when its factory values do not
/// work: the network it broadcasts, that network's key and the printer's address. Each may be left
/// out or empty. No `Debug`: it carries a key.
#[derive(Default, Deserialize)]
pub(crate) struct PrinterDetails {
    #[serde(default)]
    ssid: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    address: Option<String>,
}

impl From<PrinterDetails> for PrinterNetwork {
    fn from(details: PrinterDetails) -> Self {
        let given = |value: Option<String>| value.filter(|value| !value.is_empty());
        Self { ssid: given(details.ssid), key: given(details.password), address: given(details.address) }
    }
}

/// `erplora_set_up_wifi_printer` — gives the printer of `brand`, which broadcasts a WiFi of its own,
/// the shop's WiFi `ssid` with its `password`: the device joins the printer's network (the system
/// asks the person first), sends it the settings, lets it restart, goes back to its WiFi and waits
/// for the printer there, where it is registered. Answers it as `erplora_set_up_network_printer`
/// does. `on_step` hears `connecting` and then `searching`.
///
/// Without `printer`, the printer's network is any whose name starts with the factory one and the
/// printer is the one handing out addresses there; its fields, given, replace those. A brand whose
/// printer network has no factory password (`needs_printer_password` among the brands) needs
/// `printer.password`: the Epson WiFi's, on its label.
///
/// Refused with `printer_network_unavailable` (the printer's network was not found, or the person
/// said no), `printer_settings_not_saved`, `printer_not_supported` (something answered there, but
/// not as these printers do), `printer_unreachable` (it did not appear on the shop's WiFi),
/// `local_network_permission_denied` or `invalid_payload` (a brand not given a WiFi, an address
/// that is not one, or a password missing). The passwords go to the printer and its network and
/// nowhere else.
#[tauri::command]
pub(crate) async fn erplora_set_up_wifi_printer<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, PeripheralsState>,
    brand: Brand,
    ssid: String,
    password: String,
    printer: Option<PrinterDetails>,
    on_step: tauri::ipc::Channel<SetupStep>,
) -> Result<PrinterInfo, HardwareError> {
    let access = shell_local_network_access(&app, LOCAL_NETWORK).await;
    let wifi = ShopWifi { ssid, key: password };
    let printer = PrinterNetwork::from(printer.unwrap_or_default());
    let step = |step| {
        if let Err(e) = on_step.send(step) {
            log::warn!("shell: the page did not hear a step of the printer set-up ({e})");
        }
    };
    let join = |plan| join_printer_network(app.clone(), plan);
    Ok(setup::set_up_wifi_printer(&state.registry, brand, &wifi, &printer, access, join, step).await?)
}

/// Joins the printer's network through the Android plugin, off the async workers: it waits for the
/// person and for the printer.
async fn join_printer_network<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    plan: AccessPointPlan,
) -> erplora_peripherals::Result<PrinterVisit> {
    let visit = tauri::async_runtime::spawn_blocking(move || app.erplora_android().join_printer_network(&plan))
        .await
        .map_err(|e| PeripheralError::Io(std::io::Error::other(e.to_string())))?
        .map_err(join_error)?;
    Ok(PrinterVisit { page: visit.page, answers: visit.answers })
}

/// `erplora_find_printers_to_set_up` — the printers of `brand` that answer, each with its MAC, the
/// address it answered from and whether it already takes its address from the router. Refused
/// with `local_network_permission_denied` when the system keeps the app off the local network.
#[tauri::command]
pub(crate) async fn erplora_find_printers_to_set_up<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    brand: Brand,
) -> Result<Vec<PrinterToSetUp>, HardwareError> {
    let access = shell_local_network_access(&app, LOCAL_NETWORK).await;
    Ok(setup::find_printers_to_set_up(brand, access).await?)
}

/// A refusal of the printer's network, under the key the page branches on.
fn join_error(error: tauri_plugin_erplora_android::Error) -> PeripheralError {
    use tauri_plugin_erplora_android::Error;
    match error {
        Error::PrinterNetworkUnavailable(why) => PeripheralError::PrinterNetworkUnavailable(why),
        Error::PrinterSettingsNotSaved(why) => PeripheralError::SettingsNotSaved(why),
        Error::PrinterNotSupported(why) => PeripheralError::PrinterNotSupported(why),
        other => PeripheralError::Io(std::io::Error::other(other.to_string())),
    }
}

/// `erplora_set_up_network_printer` — switches the printer of `brand` with `mac` to take its
/// address from the router, waits for it to come back and registers it there. Answers it as the
/// scan would have; `printer_unreachable` when it does not answer or does not come back.
#[tauri::command]
pub(crate) async fn erplora_set_up_network_printer(
    state: tauri::State<'_, PeripheralsState>,
    brand: Brand,
    mac: String,
) -> Result<PrinterInfo, HardwareError> {
    Ok(setup::set_up_network_printer(&state.registry, brand, &mac).await?)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use erplora_peripherals::queue::{PrintQueue, RetryPolicy};
    use erplora_peripherals::registry::DeviceRegistry;
    use serde_json::{json, Value};
    use tauri::test::{MockRuntime, INVOKE_KEY};

    use super::*;
    use crate::test_support::tempdir;

    /// What a page gets back from one of these commands, through the IPC of a mock app whose
    /// device registry is `registry`.
    fn ask(registry: &Arc<DeviceRegistry>, command: &str, args: Value) -> Result<Value, Value> {
        use tauri::Manager;
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_erplora_android::init(|_: &tauri::ipc::Invoke<MockRuntime>| Ok(())))
            .invoke_handler(tauri::generate_handler![
                erplora_printer_setup_brands,
                erplora_set_up_network_printer,
                erplora_current_wifi,
                erplora_set_up_wifi_printer
            ])
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("mock app");
        app.manage(PeripheralsState {
            registry: registry.clone(),
            queue: PrintQueue::new(RetryPolicy::default()),
        });
        let window: tauri::WebviewWindow<MockRuntime> =
            tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
                .build()
                .expect("main window");
        tauri::test::get_ipc_response(
            &window,
            tauri::webview::InvokeRequest {
                cmd: command.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: crate::connectivity::bundled_page_url().expect("the bundled page's URL"),
                body: tauri::ipc::InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|body| body.deserialize::<Value>().expect("json answer"))
    }

    fn empty_registry() -> Arc<DeviceRegistry> {
        Arc::new(DeviceRegistry::load(tempdir().join("devices.json")))
    }

    #[test]
    fn the_screen_is_offered_the_brands_the_app_can_set_up() {
        let answer = ask(&empty_registry(), "erplora_printer_setup_brands", json!({}));

        let cable = json!([{ "id": "iggual", "name": "Iggual" }, { "id": "xprinter", "name": "Xprinter" }]);
        assert_eq!(answer, Ok(cable));
    }

    fn wifi_set_up(brand: &str) -> Value {
        json!({
            "brand": brand,
            "ssid": "Bar Pepe",
            "password": "clave-del-bar",
            "onStep": "__CHANNEL__:7",
        })
    }

    #[test]
    fn a_command_that_asks_the_android_plugin_does_not_run_on_the_main_thread() {
        // A plugin call waits for Android's main thread; a command without `async` runs there, so
        // it would wait for itself and the app would freeze.
        let source = include_str!("printer_setup.rs").split("#[cfg(test)]").next().unwrap();
        for command in source.split("#[tauri::command]").skip(1) {
            let body = command.split("\n}\n").next().unwrap();
            let signature = body.lines().find(|line| line.contains("fn erplora_")).unwrap();
            if body.contains("erplora_android()") {
                assert!(signature.contains("async fn"), "{signature}");
            }
        }
    }

    #[test]
    fn a_plugin_call_that_waits_for_the_person_runs_off_the_async_workers() {
        // Joining the printer's network and reading the WiFi's name wait while the person answers
        // Android's question; on an async worker that wait would hold the worker.
        let source = include_str!("printer_setup.rs").split("#[cfg(test)]").next().unwrap();
        for call in [".join_printer_network(", ".current_wifi()"] {
            let lines: Vec<_> = source.lines().filter(|line| line.contains(call)).collect();
            assert!(!lines.is_empty(), "{call} is not called");
            for line in lines {
                assert!(line.contains("spawn_blocking("), "{call} runs on an async worker: {line}");
            }
        }
    }

    #[test]
    fn a_device_that_cannot_join_a_printer_network_is_not_offered_the_wifi_printers() {
        // Only the Android app joins a printer's own network.
        let answer = ask(&empty_registry(), "erplora_printer_setup_brands", json!({}));

        let offered = answer.expect("the brands");
        assert!(!offered.to_string().contains("iggual_wifi"), "{offered}");
    }

    #[test]
    fn the_wifi_the_device_is_on_is_null_where_the_system_does_not_say_it() {
        let answer = ask(&empty_registry(), "erplora_current_wifi", json!({}));

        assert_eq!(answer, Ok(json!({ "ssid": null })));
    }

    #[test]
    fn a_device_that_cannot_join_the_printer_network_says_so_by_its_key() {
        let registry = empty_registry();

        let answer = ask(&registry, "erplora_set_up_wifi_printer", wifi_set_up("iggual_wifi"));

        // The bare key, and nothing of the WiFi it was given.
        assert_eq!(answer, Err(json!("printer_network_unavailable")));
        assert!(registry.get_all().is_empty());
    }

    fn with_printer(details: Value) -> Value {
        let mut args = wifi_set_up("iggual_wifi");
        args["printer"] = details;
        args
    }

    #[test]
    fn a_printer_address_given_by_hand_that_is_not_an_address_is_refused() {
        let args = with_printer(json!({ "address": "impresora.local" }));

        let answer = ask(&empty_registry(), "erplora_set_up_wifi_printer", args);

        assert_eq!(answer, Err(json!("invalid_payload")));
    }

    #[test]
    fn printer_details_left_empty_are_the_factory_ones() {
        // The screen sends its three fields even when the person leaves them empty.
        let args = with_printer(json!({ "ssid": "", "password": "", "address": "" }));

        let answer = ask(&empty_registry(), "erplora_set_up_wifi_printer", args);

        assert_eq!(answer, Err(json!("printer_network_unavailable")));
    }

    #[test]
    fn printer_details_given_by_hand_are_taken() {
        let details = json!({ "ssid": "Impresora-2", "password": "clave-de-la-impresora", "address": "192.168.4.1" });

        let answer = ask(&empty_registry(), "erplora_set_up_wifi_printer", with_printer(details));

        // Off Android nothing joins the printer's network; the details themselves were accepted.
        assert_eq!(answer, Err(json!("printer_network_unavailable")));
    }

    #[test]
    fn an_epson_without_the_printer_password_is_refused_before_anything_is_joined() {
        let answer = ask(&empty_registry(), "erplora_set_up_wifi_printer", wifi_set_up("epson_wifi"));

        assert_eq!(answer, Err(json!("invalid_payload")));
    }

    #[test]
    fn a_printer_on_the_cable_is_not_given_a_wifi() {
        let answer = ask(&empty_registry(), "erplora_set_up_wifi_printer", wifi_set_up("iggual"));

        assert_eq!(answer, Err(json!("invalid_payload")));
    }

    #[test]
    fn the_refusals_of_the_printer_network_reach_the_page_under_their_keys() {
        use tauri_plugin_erplora_android::Error;
        let refused = |error| HardwareError::from(join_error(error)).code();

        assert_eq!(refused(Error::PrinterNetworkUnavailable("x".into())), "printer_network_unavailable");
        assert_eq!(refused(Error::PrinterSettingsNotSaved("x".into())), "printer_settings_not_saved");
        assert_eq!(refused(Error::PrinterNotSupported("x".into())), "printer_not_supported");
        assert_eq!(refused(Error::PluginInvoke("x".into())), "io_error");
        assert_eq!(tauri_plugin_erplora_android::PRINTER_NETWORK_UNAVAILABLE, "printer_network_unavailable");
        assert_eq!(tauri_plugin_erplora_android::PRINTER_SETTINGS_NOT_SAVED, "printer_settings_not_saved");
    }

    #[test]
    fn a_brand_the_app_cannot_set_up_is_refused_without_touching_the_registry() {
        let registry = empty_registry();
        let args = json!({ "brand": "epson", "mac": "00:52:2C:AA:32:C5" });

        let answer = ask(&registry, "erplora_set_up_network_printer", args);

        let refused = answer.expect_err("an unknown brand was taken");
        assert!(refused.as_str().is_some_and(|why| why.contains("`brand`")), "{refused}");
        assert!(registry.get_all().is_empty());
    }
}
