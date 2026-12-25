//! The Epson TM-m30III with WiFi, as Epson documents it in its technical reference guide and in
//! the specification of its POS printer WebAPI.
//!
//! Turned on without cables and without a WiFi set, it starts SimpleAP: it broadcasts a network
//! of its own, `DIRECT-TM-m30III-<serial number>`, at 172.16.10.1, whose passphrase is the password
//! on its label (the serial number, without a label), the same as its administrator password. The
//! device joins it and sets the shop's WiFi with the WebAPI `/SET`; the printer resets to apply it.
//! Epson documents no way to read its MAC off the shop's network, so it is found there as the
//! address that starts answering on the printing port.

use std::net::SocketAddr;
use std::time::Duration;

use serde_json::json;
use tokio::time::Instant;

use super::access_point::{AccessPointPlan, ModuleExchange, PrinterVisit, SettingsForm};
use super::setup::{Patience, PrinterNetwork, ShopWifi};
use super::sweep::accepting_connections;
use super::ANNOUNCE_WINDOW;
use crate::{PeripheralError, Result};

const SIMPLE_AP_SSID: &str = "DIRECT-TM-m30III-";
const SIMPLE_AP_HOST: &str = "172.16.10.1";
const HTTPS_PORT: u16 = 443;
const SET_PATH: &str = "/PRESENTATION/ADVANCED/SETTING/SET";
const JSON: &str = "application/json; charset=UTF-8";

// Values of the WebAPI's configuration data schema.
const OBTAIN_IP_ADDR_AUTO: u8 = 0;
const WIFI_ENABLE: u8 = 1;
const INFRASTRUCTURE: u8 = 0;
/// WPA2-Personal with AES, the shop networks the printer joins with its initial settings.
const SECURITY_AES: u8 = 4;
const SET_SUCCESS: &str = "success";

/// Epson gives the printer about a minute to reset with new settings.
pub(crate) const PATIENCE: Patience =
    Patience { answer: ANNOUNCE_WINDOW, comeback: Duration::from_secs(60) };

/// What to do on the printer's SimpleAP network to give it the shop's WiFi. The printer's password
/// is needed: it is the network's passphrase and the administrator password `/SET` asks for.
pub(crate) fn access_point_plan(wifi: &ShopWifi, printer: &PrinterNetwork) -> Result<AccessPointPlan> {
    let Some(password) = printer.key.clone() else {
        return Err(PeripheralError::InvalidPayload("the printer's password is needed".into()));
    };
    let query: String = form_urlencoded::byte_serialize(password.as_bytes()).collect();
    let form = SettingsForm {
        scheme: "https",
        port: HTTPS_PORT,
        path: format!("{SET_PATH}?admin_password={query}"),
        authorization: None,
        content_type: JSON,
        body: settings(wifi),
        returns_page: true,
    };
    let module = ModuleExchange {
        host: printer.address.clone(),
        default_host: SIMPLE_AP_HOST,
        port: None,
        datagrams: Vec::new(),
    };
    Ok(AccessPointPlan {
        ssid: printer.ssid.clone().unwrap_or_else(|| SIMPLE_AP_SSID.to_owned()),
        ssid_is_prefix: printer.ssid.is_none(),
        passphrase: Some(password),
        form,
        module,
    })
}

/// The shop's WiFi and the address from the router, in the WebAPI's configuration data.
fn settings(wifi: &ShopWifi) -> String {
    json!({
        "NetworkSettings": {
            "Basic": { "ObtainIPAddr": OBTAIN_IP_ADDR_AUTO },
            "WiFi": {
                "WiFiEnable": WIFI_ENABLE,
                "ConnectionMode": INFRASTRUCTURE,
                "SSID": wifi.ssid,
                "SecuritySetting": SECURITY_AES,
                "SecurityKey": wifi.key,
            },
        },
    })
    .to_string()
}

/// Whether the printer took the settings: `/SET` answers `{"result":"success"}`. Any other answer,
/// an error reason included, comes from a printer this set-up does not know.
pub(crate) fn settings_taken(visit: &PrinterVisit) -> Result<()> {
    let answer = visit.page.as_deref().and_then(|page| serde_json::from_str::<serde_json::Value>(page).ok());
    match answer.as_ref().and_then(|answer| answer["result"].as_str()) {
        Some(SET_SUCCESS) => Ok(()),
        _ => Err(PeripheralError::PrinterNotSupported("the printer did not answer /SET with success".into())),
    }
}

/// Sweeps `targets` until one that was not answering `before` does, one sweep per
/// `patience.answer`, until `patience.comeback` runs out.
pub(crate) async fn await_new_printer(
    targets: &[SocketAddr],
    before: &[SocketAddr],
    patience: Patience,
) -> Result<SocketAddr> {
    let deadline = Instant::now() + patience.comeback;
    while Instant::now() < deadline {
        let round = Instant::now();
        let answering = accepting_connections(targets.to_vec()).await;
        if let Some(new) = answering.into_iter().find(|address| !before.contains(address)) {
            return Ok(new);
        }
        tokio::time::sleep_until((round + patience.answer).min(deadline)).await;
    }
    Err(PeripheralError::Unreachable("the printer did not appear on the shop's network".into()))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;
    use tokio::net::TcpListener;

    use super::*;
    use crate::test_support::{SwitchedOffPrinter, NOBODY_LISTENS};

    fn shop_wifi() -> ShopWifi {
        ShopWifi { ssid: "Bar Pepe".into(), key: "clave-del-bar".into() }
    }

    fn with_password(key: &str) -> PrinterNetwork {
        PrinterNetwork { ssid: None, key: Some(key.into()), address: None }
    }

    fn plan(printer: &PrinterNetwork) -> serde_json::Value {
        serde_json::to_value(access_point_plan(&shop_wifi(), printer).unwrap()).unwrap()
    }

    #[test]
    fn the_printer_network_is_its_simpleap_one_joined_with_the_password_on_its_label() {
        let plan = plan(&with_password("X6ZG012345"));

        assert_eq!(plan["ssid"], "DIRECT-TM-m30III-");
        assert_eq!(plan["ssidIsPrefix"], true);
        assert_eq!(plan["passphrase"], "X6ZG012345");
    }

    #[test]
    fn a_network_name_given_by_hand_is_joined_by_that_name() {
        let printer = PrinterNetwork { ssid: Some("DIRECT-TM-m30III-X6ZG012345".into()), ..with_password("p") };

        let plan = plan(&printer);

        assert_eq!(plan["ssid"], "DIRECT-TM-m30III-X6ZG012345");
        assert_eq!(plan["ssidIsPrefix"], false);
    }

    #[test]
    fn without_the_printer_password_no_network_is_joined() {
        let factory = PrinterNetwork { ssid: None, key: None, address: None };

        let refused = access_point_plan(&shop_wifi(), &factory).err().map(|e| e.code());

        assert_eq!(refused, Some("invalid_payload"));
    }

    #[test]
    fn the_shop_wifi_is_set_through_the_webapi_with_the_address_in_automatic() {
        let form = plan(&with_password("X6ZG012345"))["form"].clone();

        assert_eq!(form["scheme"], "https");
        assert_eq!(form["port"], 443);
        assert_eq!(form["path"], "/PRESENTATION/ADVANCED/SETTING/SET?admin_password=X6ZG012345");
        assert_eq!(form["contentType"], "application/json; charset=UTF-8");
        assert!(form.get("authorization").is_none(), "{form}");
        assert_eq!(form["returnsPage"], true);
        let body: serde_json::Value = serde_json::from_str(form["body"].as_str().unwrap()).unwrap();
        assert_eq!(
            body,
            json!({
                "NetworkSettings": {
                    "Basic": { "ObtainIPAddr": 0 },
                    "WiFi": {
                        "WiFiEnable": 1,
                        "ConnectionMode": 0,
                        "SSID": "Bar Pepe",
                        "SecuritySetting": 4,
                        "SecurityKey": "clave-del-bar",
                    },
                },
            })
        );
    }

    #[test]
    fn the_admin_password_is_escaped_in_the_query() {
        let form = plan(&with_password("a b&c=d"))["form"].clone();

        assert_eq!(form["path"], "/PRESENTATION/ADVANCED/SETTING/SET?admin_password=a+b%26c%3Dd");
    }

    #[test]
    fn the_printer_is_spoken_to_at_its_simpleap_address_unless_given_and_sent_no_datagrams() {
        let factory = plan(&with_password("p"))["module"].clone();
        let by_hand = PrinterNetwork { address: Some("192.168.223.1".into()), ..with_password("p") };

        assert_eq!(factory, json!({ "defaultHost": "172.16.10.1", "datagrams": [] }));
        assert_eq!(plan(&by_hand)["module"]["host"], "192.168.223.1");
    }

    fn visit(page: Option<&str>) -> PrinterVisit {
        PrinterVisit { page: page.map(str::to_owned), answers: Vec::new() }
    }

    #[test]
    fn a_printer_that_answers_success_took_its_settings() {
        assert!(settings_taken(&visit(Some(r#"{"result":"success"}"#))).is_ok());
    }

    #[test]
    fn any_other_answer_is_a_printer_this_set_up_does_not_know() {
        for page in [Some(r#"{"result":"error"}"#), Some("{}"), Some("<html></html>"), None] {
            let refused = settings_taken(&visit(page)).err().map(|e| e.code());

            assert_eq!(refused, Some("printer_not_supported"), "{page:?}");
        }
    }

    #[test]
    fn the_printer_gets_about_a_minute_to_restart_with_its_new_settings() {
        assert_eq!(PATIENCE.comeback, Duration::from_secs(60));
    }

    const QUICK: Patience =
        Patience { answer: Duration::from_millis(50), comeback: Duration::from_millis(1500) };

    /// macOS drops the connect to a port that is bound but not listening instead of refusing it,
    /// so there the printer is found a whole connect timeout after it starts listening.
    const UNTIL_IT_APPEARS: Patience =
        Patience { answer: QUICK.answer, comeback: Duration::from_secs(5) };

    #[tokio::test]
    async fn the_printer_is_the_one_that_starts_listening_on_the_network() {
        let already_there = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let before = [already_there.local_addr().unwrap()];
        let printer = SwitchedOffPrinter::new();
        let printer_at = printer.addr;
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let listening = printer.switch_on();
            tokio::time::sleep(Duration::from_secs(5)).await;
            drop(listening);
        });

        let found =
            await_new_printer(&[before[0], printer_at], &before, UNTIL_IT_APPEARS).await.unwrap();

        assert_eq!(found, printer_at);
    }

    #[tokio::test]
    async fn a_printer_that_never_appears_is_unreachable_once_its_time_is_up() {
        let already_there = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let before = [already_there.local_addr().unwrap()];
        let started = std::time::Instant::now();

        let outcome = await_new_printer(&[before[0], NOBODY_LISTENS], &before, QUICK).await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("printer_unreachable"));
        assert!(started.elapsed() >= QUICK.comeback, "gave up after {:?}", started.elapsed());
        assert!(started.elapsed() < QUICK.comeback * 3, "took {:?}", started.elapsed());
    }
}
