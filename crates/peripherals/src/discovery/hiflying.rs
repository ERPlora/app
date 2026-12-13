//! The Hi-Flying WiFi modules (the HF-LPB100 family), the board inside the Iggual TP EASY 80 WiFi
//! (module `WF-B30D`). The module serves a settings page on port 80, behind a Basic login, and on
//! UDP 48899 answers `HF-A11ASSISTHREAD` with `<address>,<MAC>,<model>`; after a `+ok` it takes AT
//! commands, `AT+Z` restarting it. It only uses new WiFi settings after a restart.
//!
//! After a factory reset the printer broadcasts an open network of its own. The device joins it,
//! posts the shop's WiFi to the settings page and restarts the module ([`access_point_plan`]);
//! the printer then joins the shop's WiFi and is found there by its MAC ([`await_on_network`]).
//! Joining the printer's network is the device's job; what to send there is here.
//!
//! Only one unit has been seen, so the factory values are taken loosely: the network is any whose
//! name starts with the factory one, and the module is the one handing out addresses on it. The
//! person may give both, and the network's key, off the printer's configuration sheet.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use serde::Serialize;
use tokio::time::Instant;

use super::setup::{Patience, PrinterNetwork};
use super::udp::{ask_for_macs, broadcast_socket, next_answer};
use super::{AnnouncedPrinter, ANNOUNCE_WINDOW};
use crate::registry::mac::normalize_mac;
use crate::{PeripheralError, Result};

/// The UDP port the module listens on for its discovery and AT protocol.
pub const ASSIST_PORT: u16 = 48899;

// Factory values of the TP EASY 80 WiFi after a reset, read off its settings page.
const ACCESS_POINT_SSID: &str = "Printer";
const MODULE_HOST: &str = "10.10.100.254";
const HTTP_PORT: u16 = 80;
const SETTINGS_PATH: &str = "/save_action.html";
/// `admin:admin`, the settings page's factory login.
const AUTHORIZATION: &str = "Basic YWRtaW46YWRtaW4=";

const GREETING: &str = "HF-A11ASSISTHREAD";
/// Takes the module's answer to the greeting; after it, the module takes AT commands.
const ACKNOWLEDGE: &str = "+ok";
const RESTART: &str = "AT+Z\r";

/// Where a printer on the shop's WiFi is asked: the limited broadcast.
pub(crate) const NETWORK_TARGET: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, ASSIST_PORT));

/// It joins the shop's WiFi 20 to 40 s after its restart.
pub(crate) const PATIENCE: Patience =
    Patience { answer: ANNOUNCE_WINDOW, comeback: Duration::from_secs(60) };

/// What the device does on the network a printer broadcasts after a factory reset: join it (any
/// network whose name starts with `ssid` when `ssid_is_prefix`), post the settings form to the
/// module, then send it the datagrams in order. It carries the shop's WiFi key and maybe the
/// printer network's, so it is never logged.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessPointPlan {
    ssid: String,
    ssid_is_prefix: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    passphrase: Option<String>,
    form: SettingsForm,
    module: ModuleExchange,
}

/// The settings form, as the module's page posts it.
#[derive(Serialize)]
struct SettingsForm {
    port: u16,
    path: &'static str,
    authorization: &'static str,
    body: String,
}

/// Where the module listens, and the datagrams sent to it in order. Without a `host` the module is
/// the one handing out addresses on its network, and `default_host` if the network does not say.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModuleExchange {
    #[serde(skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    default_host: &'static str,
    port: u16,
    datagrams: Vec<Datagram>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Datagram {
    text: &'static str,
    awaits_answer: bool,
}

/// The settings that take the printer to the shop's WiFi `ssid` with `key` (WPA2, AES) and to the
/// router's address.
fn settings_form(ssid: &str, key: &str) -> SettingsForm {
    let body = form_urlencoded::Serializer::new(String::new())
        .append_pair("wifi_ssid", ssid)
        .append_pair("wifi_key", key)
        .append_pair("EncType", "WPA2PSK")
        .append_pair("EncAlgorithm", "AES")
        .append_pair("setting_dhcp", "DHCP")
        .finish();
    SettingsForm { port: HTTP_PORT, path: SETTINGS_PATH, authorization: AUTHORIZATION, body }
}

/// What to do on a printer's own network to give it the shop's WiFi `ssid` with `key`.
pub(crate) fn access_point_plan(ssid: &str, key: &str, printer: &PrinterNetwork) -> AccessPointPlan {
    let datagrams = vec![
        Datagram { text: GREETING, awaits_answer: true },
        Datagram { text: ACKNOWLEDGE, awaits_answer: false },
        Datagram { text: RESTART, awaits_answer: true },
    ];
    let module = ModuleExchange {
        host: printer.address.clone(),
        default_host: MODULE_HOST,
        port: ASSIST_PORT,
        datagrams,
    };
    AccessPointPlan {
        ssid: printer.ssid.clone().unwrap_or_else(|| ACCESS_POINT_SSID.to_owned()),
        ssid_is_prefix: printer.ssid.is_none(),
        passphrase: printer.key.clone(),
        form: settings_form(ssid, key),
        module,
    }
}

/// The MAC in a module's answer to the greeting, as the registry keys MACs.
pub(crate) fn mac_in_answer(answer: &str) -> Option<String> {
    let mut fields = answer.trim().split(',');
    fields.next()?.parse::<Ipv4Addr>().ok()?;
    let hex = fields.next()?;
    if hex.len() != 12 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let octets: Vec<&str> = (0..hex.len()).step_by(2).map(|at| &hex[at..at + 2]).collect();
    Some(normalize_mac(&octets.join(":")))
}

/// The MAC of the module that answered the greeting, the first datagram of an [`AccessPointPlan`].
/// A greeting answered in another way than `<address>,<MAC>,<model>` came from another family.
pub(crate) fn module_mac(answers: &[Option<String>]) -> Result<String> {
    match answers.first() {
        Some(Some(answer)) => mac_in_answer(answer).ok_or_else(|| {
            PeripheralError::PrinterNotSupported("the module answered the greeting in another way".into())
        }),
        _ => Err(PeripheralError::SettingsNotSaved(
            "the printer did not answer on its own network".into(),
        )),
    }
}

/// Asks `targets` for the WiFi modules there and gathers the answers that arrive within `window`,
/// one per printer: its MAC and the address it answered from.
pub(crate) async fn find(targets: &[SocketAddr], window: Duration) -> Vec<AnnouncedPrinter> {
    let mac_of = |reply: &[u8]| mac_in_answer(std::str::from_utf8(reply).ok()?);
    ask_for_macs(targets, GREETING.as_bytes(), window, mac_of).await
}

/// Asks for the printer with `mac` at `target` until it answers or `patience.comeback` runs out,
/// one question per `patience.answer`. While the device goes back to its own WiFi a question may
/// not leave it: it is asked again.
pub(crate) async fn await_on_network(
    target: SocketAddr,
    mac: &str,
    patience: Patience,
) -> Result<AnnouncedPrinter> {
    let mac = normalize_mac(mac);
    let socket = broadcast_socket().await?;
    let deadline = Instant::now() + patience.comeback;
    let its_answer = |reply: &[u8]| {
        let found = mac_in_answer(std::str::from_utf8(reply).ok()?)?;
        (found == mac).then_some(())
    };
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let window = Instant::now() + left.min(patience.answer);
        if let Err(e) = socket.send_to(GREETING.as_bytes(), target).await {
            tracing::debug!("the question for the printer {mac} could not leave the device: {e}");
        }
        if let Some(((), from)) = next_answer(&socket, window, its_answer).await {
            return Ok(AnnouncedPrinter { mac, ip: from.ip().to_string() });
        }
    }
    Err(PeripheralError::Unreachable(format!("the printer {mac} did not appear on the network")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::test_support::{hiflying_module, WIFI_MODULE_ANSWER, WIFI_PRINTER_MAC};

    const QUICK: Patience =
        Patience { answer: Duration::from_millis(100), comeback: Duration::from_millis(1500) };

    #[test]
    fn the_settings_give_the_shop_wifi_with_wpa2_aes_and_the_address_from_the_router() {
        let form = serde_json::to_value(settings_form("Bar Pepe", "clave&=+ñ")).unwrap();

        assert_eq!(
            form["body"],
            "wifi_ssid=Bar+Pepe&wifi_key=clave%26%3D%2B%C3%B1&EncType=WPA2PSK&EncAlgorithm=AES\
             &setting_dhcp=DHCP"
        );
    }

    #[test]
    fn a_printer_after_a_factory_reset_is_joined_sent_the_settings_and_restarted() {
        let plan = serde_json::to_value(access_point_plan("Bar", "12345678", &factory())).unwrap();

        // Only one unit has been seen: any network whose name starts with the factory one is
        // offered, and the module's address is the one its network hands out.
        assert_eq!(
            plan,
            json!({
                "ssid": "Printer",
                "ssidIsPrefix": true,
                "form": {
                    "port": 80,
                    "path": "/save_action.html",
                    "authorization": "Basic YWRtaW46YWRtaW4=",
                    "body": "wifi_ssid=Bar&wifi_key=12345678&EncType=WPA2PSK&EncAlgorithm=AES\
                             &setting_dhcp=DHCP",
                },
                "module": {
                    "defaultHost": "10.10.100.254",
                    "port": 48899,
                    "datagrams": [
                        { "text": "HF-A11ASSISTHREAD", "awaitsAnswer": true },
                        { "text": "+ok", "awaitsAnswer": false },
                        { "text": "AT+Z\r", "awaitsAnswer": true },
                    ],
                },
            })
        );
    }

    fn factory() -> PrinterNetwork {
        PrinterNetwork { ssid: None, key: None, address: None }
    }

    #[test]
    fn the_details_given_by_hand_replace_the_factory_values() {
        let by_hand = PrinterNetwork {
            ssid: Some("Impresora-2".into()),
            key: Some("clave-de-la-impresora".into()),
            address: Some("192.168.4.1".into()),
        };

        let plan = serde_json::to_value(access_point_plan("Bar", "12345678", &by_hand)).unwrap();

        assert_eq!(plan["ssid"], "Impresora-2");
        assert_eq!(plan["ssidIsPrefix"], false);
        assert_eq!(plan["passphrase"], "clave-de-la-impresora");
        assert_eq!(plan["module"]["host"], "192.168.4.1");
        assert_eq!(plan["module"]["defaultHost"], "10.10.100.254");
    }

    #[test]
    fn a_factory_network_has_no_key_nor_a_fixed_address() {
        let plan = serde_json::to_value(access_point_plan("Bar", "12345678", &factory())).unwrap();

        assert!(plan.get("passphrase").is_none(), "{plan}");
        assert!(plan["module"].get("host").is_none(), "{plan}");
    }

    #[test]
    fn the_answer_to_the_greeting_carries_the_module_mac() {
        assert_eq!(mac_in_answer(WIFI_MODULE_ANSWER).as_deref(), Some(WIFI_PRINTER_MAC));
        // On its own network it does not know its address yet.
        let own_network = "0.0.0.0,a4b039f38318,WF-B30D\r\n";
        assert_eq!(mac_in_answer(own_network).as_deref(), Some(WIFI_PRINTER_MAC));
    }

    #[test]
    fn what_is_not_an_answer_to_the_greeting_carries_no_mac() {
        for not_an_answer in [
            "+ok",
            "",
            "HF-A11ASSISTHREAD",
            "192.168.100.37,A4B039F383,WF-B30D",
            "192.168.100.37,A4B039F38318ZZ,WF-B30D",
            "printer,A4B039F38318,WF-B30D",
            "192.168.100.37",
        ] {
            assert_eq!(mac_in_answer(not_an_answer), None, "{not_an_answer:?}");
        }
    }

    fn said(answers: &[Option<&str>]) -> Vec<Option<String>> {
        answers.iter().map(|answer| answer.map(str::to_owned)).collect()
    }

    #[test]
    fn the_mac_is_taken_from_the_module_answer_to_the_greeting() {
        let answered = said(&[Some(WIFI_MODULE_ANSWER), None, Some("+ok")]);

        assert_eq!(module_mac(&answered).unwrap(), WIFI_PRINTER_MAC);
    }

    #[test]
    fn a_greeting_nobody_answered_did_not_save_the_settings() {
        for unanswered in [said(&[None, None, Some("+ok")]), Vec::new()] {
            let refused = module_mac(&unanswered).unwrap_err();

            assert_eq!(refused.code(), "printer_settings_not_saved", "{unanswered:?}");
        }
    }

    #[test]
    fn a_greeting_answered_another_way_is_a_printer_of_another_family() {
        let answered = said(&[Some("+ERR=-1"), None, Some("+ok")]);

        assert_eq!(module_mac(&answered).unwrap_err().code(), "printer_not_supported");
    }

    #[test]
    fn a_printer_on_the_shop_network_is_asked_by_the_limited_broadcast() {
        assert_eq!(NETWORK_TARGET.to_string(), "255.255.255.255:48899");
        assert_eq!(PATIENCE.comeback, Duration::from_secs(60));
    }

    #[tokio::test]
    async fn the_wifi_printers_that_answer_are_found_with_their_mac_and_address() {
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::ZERO).await;

        let found = find(&[module.address, module.address], QUICK.answer).await;

        let at_loopback = AnnouncedPrinter { mac: WIFI_PRINTER_MAC.into(), ip: "127.0.0.1".into() };
        assert_eq!(found, [at_loopback], "asked twice, found once");
    }

    #[tokio::test]
    async fn a_datagram_that_is_not_a_module_answer_is_no_printer() {
        let module = hiflying_module("+ok", Duration::ZERO).await;

        let found = find(&[module.address], QUICK.answer).await;

        assert!(found.is_empty(), "{found:?}");
    }

    #[tokio::test]
    async fn a_printer_that_joins_the_shop_network_later_is_found_by_its_mac() {
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::from_millis(400)).await;

        let printer = await_on_network(module.address, WIFI_PRINTER_MAC, QUICK).await.unwrap();

        let found = AnnouncedPrinter { mac: WIFI_PRINTER_MAC.into(), ip: "127.0.0.1".into() };
        assert_eq!(printer, found);
        assert!(module.greetings() > 1, "found before it joined");
        // One question per window: the network is not flooded while the printer restarts.
        assert!(module.greetings() <= 6, "asked {} times", module.greetings());
    }

    #[tokio::test]
    async fn the_mac_asked_for_may_be_written_in_any_spelling() {
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::ZERO).await;

        let printer = await_on_network(module.address, "a4-b0-39-f3-83-18", QUICK).await.unwrap();

        assert_eq!(printer.mac, WIFI_PRINTER_MAC);
    }

    #[tokio::test]
    async fn another_printer_answering_is_not_taken_for_the_one_set_up() {
        let other = hiflying_module("192.168.100.40,A4B039000001,WF-B30D", Duration::ZERO).await;

        let outcome = await_on_network(other.address, WIFI_PRINTER_MAC, QUICK).await;

        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
        assert!(other.greetings() > 1, "it was not asked");
    }

    #[tokio::test]
    async fn a_printer_that_never_appears_is_unreachable_once_the_patience_runs_out() {
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::from_secs(60)).await;
        let started = std::time::Instant::now();

        let outcome = await_on_network(module.address, WIFI_PRINTER_MAC, QUICK).await;

        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
        assert!(started.elapsed() >= QUICK.comeback, "gave up after {:?}", started.elapsed());
        assert!(started.elapsed() < QUICK.comeback * 2, "took {:?}", started.elapsed());
    }

    #[tokio::test]
    async fn a_question_that_cannot_leave_the_device_is_asked_again_until_the_patience_runs_out() {
        // While the device goes back to its own WiFi a question may not leave it. An IPv6
        // address from an IPv4 socket stands for that: the system refuses to send it.
        let nowhere: SocketAddr = "[::1]:48899".parse().unwrap();
        let started = std::time::Instant::now();

        let outcome = await_on_network(nowhere, WIFI_PRINTER_MAC, QUICK).await;

        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
        assert!(started.elapsed() >= QUICK.comeback, "gave up after {:?}", started.elapsed());
    }
}
