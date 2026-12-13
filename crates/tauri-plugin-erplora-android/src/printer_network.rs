//! A printer's own WiFi network: joining it for a moment to give a printer out of the box the
//! shop's WiFi, and the name of the WiFi the device is on, to fill in the shop's.

use serde::{Deserialize, Serialize};
use tauri::Runtime;

#[cfg(target_os = "android")]
use crate::Empty;
use crate::{Error, ErploraAndroid};

/// The device could not join the printer's network: not found in time, or the person said no.
/// Mirror of `ModuleVisit.PRINTER_NETWORK_UNAVAILABLE`.
pub const PRINTER_NETWORK_UNAVAILABLE: &str = "printer_network_unavailable";

/// The printer did not answer on its network or did not take the settings. Mirror of
/// `ModuleVisit.PRINTER_SETTINGS_NOT_SAVED`.
pub const PRINTER_SETTINGS_NOT_SAVED: &str = "printer_settings_not_saved";

/// A device answered on the printer's network, but not as the printers the app sets up do. Mirror
/// of `ModuleVisit.PRINTER_NOT_SUPPORTED`.
pub const PRINTER_NOT_SUPPORTED: &str = "printer_not_supported";

// The Kotlin commands (`PrinterNetworkCommands`). Only Rust calls them: they are in neither
// `build.rs` nor the default permissions.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const JOINS_PRINTER_NETWORKS_COMMAND: &str = "joinsPrinterNetworks";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const JOIN_PRINTER_NETWORK_COMMAND: &str = "joinPrinterNetwork";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const CURRENT_WIFI_COMMAND: &str = "currentWifi";

#[derive(Debug, Deserialize)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
struct JoinsAnswer {
    joins: bool,
}

/// What the device brought back from the printer's network: what the module said to each
/// datagram (`null` for none) and the page that answered the settings form, when the plan asked
/// for it.
#[derive(Debug, Deserialize)]
pub struct PrinterNetworkVisit {
    pub answers: Vec<Option<String>>,
    #[serde(default)]
    pub page: Option<String>,
}

/// `ssid` absent when the system does not name the WiFi.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
struct CurrentWifiAnswer {
    #[serde(default)]
    ssid: Option<String>,
}

/// Which refusal Kotlin sent back: Tauri renders it as text with the code in it.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn classify_join_error(message: String) -> Error {
    if message.contains(PRINTER_NETWORK_UNAVAILABLE) {
        Error::PrinterNetworkUnavailable(message)
    } else if message.contains(PRINTER_SETTINGS_NOT_SAVED) {
        Error::PrinterSettingsNotSaved(message)
    } else if message.contains(PRINTER_NOT_SUPPORTED) {
        Error::PrinterNotSupported(message)
    } else {
        Error::PluginInvoke(message)
    }
}

impl<R: Runtime> ErploraAndroid<R> {
    /// Whether this device can join a printer's own network: Android 10 or later, with WiFi.
    pub fn joins_printer_networks(&self) -> Result<bool, Error> {
        #[cfg(target_os = "android")]
        {
            return self
                .0
                .run_mobile_plugin::<JoinsAnswer>(JOINS_PRINTER_NETWORKS_COMMAND, Empty {})
                .map(|answer| answer.joins)
                .map_err(|e| Error::PluginInvoke(e.to_string()));
        }
        #[cfg(not(target_os = "android"))]
        Ok(false)
    }

    /// Joins the network `plan` names, does there what it says (post the settings form, send the
    /// module its datagrams) and lets the network go, answering what the module said to each
    /// datagram and, when the plan asks, the page that answered the form. `plan` carries the shop's
    /// WiFi key: it goes to the printer and nowhere else.
    ///
    /// ⚠️ **Blocks** while the person answers the system's question and the printer is spoken to:
    /// call it from a blocking thread.
    pub fn join_printer_network(&self, plan: &impl Serialize) -> Result<PrinterNetworkVisit, Error> {
        #[cfg(target_os = "android")]
        {
            return self
                .0
                .run_mobile_plugin::<PrinterNetworkVisit>(JOIN_PRINTER_NETWORK_COMMAND, plan)
                .map_err(|e| classify_join_error(e.to_string()));
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = plan;
            Err(Error::PrinterNetworkUnavailable("only the Android app joins a printer's network".into()))
        }
    }

    /// The name of the WiFi the device is on; `None` when the system does not say it. Android says
    /// it only to an app allowed the location, which is asked for here when missing.
    ///
    /// ⚠️ **Blocks** while the person answers the system's question: call it from a blocking thread.
    pub fn current_wifi(&self) -> Result<Option<String>, Error> {
        #[cfg(target_os = "android")]
        {
            return self
                .0
                .run_mobile_plugin::<CurrentWifiAnswer>(CURRENT_WIFI_COMMAND, Empty {})
                .map(|answer| answer.ssid)
                .map_err(|e| Error::PluginInvoke(e.to_string()));
        }
        #[cfg(not(target_os = "android"))]
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn what_the_module_said_reads_as_kotlin_sends_it() {
        let answer: PrinterNetworkVisit = serde_json::from_value(serde_json::json!({
            "answers": ["10.10.100.254,A4B039F38318,WF-B30D", null, "+ok"]
        }))
        .unwrap();

        let said = [Some("10.10.100.254,A4B039F38318,WF-B30D".to_string()), None, Some("+ok".to_string())];
        assert_eq!(answer.answers, said);
        assert_eq!(answer.page, None, "no page was asked for");
    }

    #[test]
    fn the_page_that_answered_the_settings_reads_as_kotlin_sends_it() {
        let answer: PrinterNetworkVisit = serde_json::from_value(serde_json::json!({
            "answers": [],
            "page": "{\"result\":\"success\"}",
        }))
        .unwrap();

        assert_eq!(answer.page.as_deref(), Some("{\"result\":\"success\"}"));
        assert!(answer.answers.is_empty());
    }

    #[test]
    fn a_wifi_the_system_does_not_name_reads_as_none() {
        let unnamed: CurrentWifiAnswer = serde_json::from_value(serde_json::json!({})).unwrap();
        let named: CurrentWifiAnswer = serde_json::from_value(serde_json::json!({ "ssid": "Bar" })).unwrap();

        assert_eq!(unnamed.ssid, None);
        assert_eq!(named.ssid.as_deref(), Some("Bar"));
    }

    #[test]
    fn a_refusal_keeps_the_code_the_shell_branches_on() {
        let unavailable = classify_join_error(format!("[{PRINTER_NETWORK_UNAVAILABLE}] not found"));
        let not_saved = classify_join_error(format!("[{PRINTER_SETTINGS_NOT_SAVED}] timed out"));
        let not_supported = classify_join_error(format!("[{PRINTER_NOT_SUPPORTED}] HTTP 404"));
        let other = classify_join_error("Plugin erplora-android not initialized".into());

        assert!(matches!(unavailable, Error::PrinterNetworkUnavailable(_)), "{unavailable}");
        assert!(matches!(not_saved, Error::PrinterSettingsNotSaved(_)), "{not_saved}");
        assert!(matches!(not_supported, Error::PrinterNotSupported(_)), "{not_supported}");
        assert!(matches!(other, Error::PluginInvoke(_)), "{other}");
        assert!(unavailable.to_string().starts_with(PRINTER_NETWORK_UNAVAILABLE), "{unavailable}");
    }

    #[test]
    fn rust_and_kotlin_spell_the_commands_and_the_refusals_the_same_way() {
        let commands = without_kotlin_comments(PRINTER_NETWORK_COMMANDS_KT);
        for command in [JOINS_PRINTER_NETWORKS_COMMAND, JOIN_PRINTER_NETWORK_COMMAND, CURRENT_WIFI_COMMAND] {
            assert!(
                commands.contains(&format!("fun {command}(invoke: Invoke)")),
                "{command} is not a command of PrinterNetworkCommands.kt: the call would answer \
                 `command not found` on a real device only"
            );
        }
        for code in [PRINTER_NETWORK_UNAVAILABLE, PRINTER_SETTINGS_NOT_SAVED, PRINTER_NOT_SUPPORTED] {
            assert!(MODULE_VISIT_KT.contains(&format!("\"{code}\"")), "{code} is not in ModuleVisit.kt");
        }
        for key in ["\"joins\"", "\"answers\"", "\"page\"", "\"ssid\""] {
            let kotlin = format!("{PRINTER_NETWORK_COMMANDS_KT}{PRINTER_NETWORK_KT}");
            assert!(kotlin.contains(&format!("put({key}")), "Kotlin does not answer under {key}");
        }
    }

    #[test]
    fn the_wifi_name_asks_for_the_location_it_is_missing() {
        // Android names the WiFi only to an app allowed the location: without asking for it the
        // person sees «WiFi network» empty even on a device that is on WiFi.
        let commands = without_kotlin_comments(PRINTER_NETWORK_COMMANDS_KT);
        let body = commands
            .split("fun currentWifi(invoke: Invoke)")
            .nth(1)
            .and_then(|rest| rest.split("\n    }").next())
            .expect("no Kotlin currentWifi command");

        assert!(body.contains("PrinterNetwork.locationToAsk(activity)"), "currentWifi does not look at the location:{body}");
        assert!(
            body.contains("requestPermissionForAliases(") && body.contains("WIFI_NAME_ANSWERED"),
            "currentWifi never asks for the location, or not with the callback that answers it:{body}"
        );
    }

    /// Every key of `value`, at any depth.
    fn keys(value: &serde_json::Value, into: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, inner) in map {
                    into.push(key.clone());
                    keys(inner, into);
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| keys(item, into)),
            _ => {}
        }
    }

    #[test]
    fn every_key_of_a_plan_is_a_property_kotlin_reads() {
        // The shape `erplora-peripherals` sends (`access_point::AccessPointPlan`). Kotlin reads it
        // into its argument classes by name: a key it has no property for is dropped in silence.
        let plan = serde_json::json!({
            "ssid": "Printer",
            "ssidIsPrefix": true,
            "passphrase": "x",
            "form": {
                "scheme": "https",
                "port": 443,
                "path": "/PRESENTATION/ADVANCED/SETTING/SET?admin_password=x",
                "authorization": "Basic x",
                "contentType": "application/json; charset=UTF-8",
                "body": "",
                "returnsPage": true,
            },
            "module": {
                "host": "192.168.4.1",
                "defaultHost": "10.10.100.254",
                "port": 48899,
                "datagrams": [{ "text": "HF-A11ASSISTHREAD", "awaitsAnswer": true }],
            },
        });
        let mut sent = Vec::new();
        keys(&plan, &mut sent);

        let arguments = without_kotlin_comments(PRINTER_NETWORK_COMMANDS_KT);
        for key in sent {
            assert!(arguments.contains(&format!("var {key}:")), "Kotlin reads no `{key}`");
        }
    }

    #[test]
    fn a_desktop_does_not_join_a_printer_network() {
        let desktop = ErploraAndroid::<tauri::Wry>(std::marker::PhantomData);

        assert!(!desktop.joins_printer_networks().unwrap());
        let joined = desktop.join_printer_network(&serde_json::json!({}));
        assert!(matches!(joined, Err(Error::PrinterNetworkUnavailable(_))), "{joined:?}");
        assert_eq!(desktop.current_wifi().unwrap(), None);
    }
}
