//! Setting up a network printer straight out of the box, from the printers screen: which brands
//! the app can set up, which printers of a brand answer (even at their factory address, on another
//! network), and switching the one the person picks to take its address from the router, so it is
//! registered ready for its role.

use erplora_peripherals::discovery::setup::{self, Brand, BrandInfo, PrinterToSetUp};
use erplora_peripherals::protocol::PrinterInfo;

use crate::hardware::{HardwareError, PeripheralsState};
use crate::printer_discovery::shell_local_network_access;

/// `erplora_printer_setup_brands` — the brands the app can set up: the only ones the screen
/// offers.
#[tauri::command]
pub(crate) fn erplora_printer_setup_brands() -> Vec<BrandInfo> {
    setup::brands()
}

/// `erplora_find_printers_to_set_up` — the printers of `brand` that answer, each with its MAC, the
/// address it answered from and whether it already takes its address from the router. Refused
/// with `local_network_permission_denied` when the system keeps the app off the local network.
#[tauri::command]
pub(crate) async fn erplora_find_printers_to_set_up<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    brand: Brand,
) -> Result<Vec<PrinterToSetUp>, HardwareError> {
    let access = shell_local_network_access(&app);
    Ok(setup::find_printers_to_set_up(brand, access).await?)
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
            .invoke_handler(tauri::generate_handler![
                erplora_printer_setup_brands,
                erplora_set_up_network_printer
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

        assert_eq!(answer, Ok(json!([{ "id": "iggual", "name": "Iggual" }])));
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
