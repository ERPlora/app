//! What the device does on the network a WiFi printer broadcasts of its own to give it the shop's
//! WiFi: join it (any network whose name starts with `ssid` when `ssid_is_prefix`), post the
//! printer's settings form there, then send its module the datagrams in order. Joining is the
//! device's job; what to send there is each brand's.

use serde::Serialize;

/// It carries the shop's WiFi key and maybe the printer network's, so it is never logged.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessPointPlan {
    pub(crate) ssid: String,
    pub(crate) ssid_is_prefix: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) passphrase: Option<String>,
    pub(crate) form: SettingsForm,
    pub(crate) module: ModuleExchange,
}

/// The settings form, as the printer's page takes it: `path` may carry a query. With
/// `returns_page` the device brings back what the page answered, for the brand to read it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsForm {
    pub(crate) scheme: &'static str,
    pub(crate) port: u16,
    pub(crate) path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) authorization: Option<&'static str>,
    pub(crate) content_type: &'static str,
    pub(crate) body: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) returns_page: bool,
}

/// Where the module listens, and the datagrams sent to it in order. Without a `host` the module is
/// the one handing out addresses on its network, and `default_host` if the network does not say.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModuleExchange {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) host: Option<String>,
    pub(crate) default_host: &'static str,
    /// Where it takes the datagrams; none without datagrams.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) port: Option<u16>,
    pub(crate) datagrams: Vec<Datagram>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Datagram {
    pub(crate) text: &'static str,
    pub(crate) awaits_answer: bool,
}

/// What the device brings back from the printer's network: the page that answered the settings
/// form, when the plan asks for it, and what the module said to each datagram (`None`, nothing).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrinterVisit {
    pub page: Option<String>,
    pub answers: Vec<Option<String>>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_plan_reaches_the_device_under_the_names_it_reads() {
        let plan = AccessPointPlan {
            ssid: "Printer".into(),
            ssid_is_prefix: true,
            passphrase: None,
            form: SettingsForm {
                scheme: "http",
                port: 80,
                path: "/save".into(),
                authorization: Some("Basic x"),
                content_type: "application/x-www-form-urlencoded",
                body: "a=1".into(),
                returns_page: false,
            },
            module: ModuleExchange {
                host: None,
                default_host: "10.10.100.254",
                port: Some(48899),
                datagrams: vec![Datagram { text: "AT+Z\r", awaits_answer: true }],
            },
        };

        assert_eq!(
            serde_json::to_value(plan).unwrap(),
            json!({
                "ssid": "Printer",
                "ssidIsPrefix": true,
                "form": {
                    "scheme": "http",
                    "port": 80,
                    "path": "/save",
                    "authorization": "Basic x",
                    "contentType": "application/x-www-form-urlencoded",
                    "body": "a=1",
                },
                "module": {
                    "defaultHost": "10.10.100.254",
                    "port": 48899,
                    "datagrams": [{ "text": "AT+Z\r", "awaitsAnswer": true }],
                },
            })
        );
    }

    #[test]
    fn a_form_without_a_login_that_brings_back_its_page_says_so() {
        let form = SettingsForm {
            scheme: "https",
            port: 443,
            path: "/set".into(),
            authorization: None,
            content_type: "application/json; charset=UTF-8",
            body: "{}".into(),
            returns_page: true,
        };

        let sent = serde_json::to_value(form).unwrap();

        assert!(sent.get("authorization").is_none(), "{sent}");
        assert_eq!(sent["returnsPage"], true);
    }
}
