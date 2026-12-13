//! Setting up a network printer straight out of the box. It leaves the factory at a fixed address
//! that is rarely the shop's, so the app cannot reach it to print. Its maker's protocol still finds
//! it there, even on another network, and switches it to take its address from the router; once it
//! comes back at that address it is registered by its MAC, ready to be given its role.
//!
//! One brand, one protocol module with those two steps. Only the brands listed here are offered.
//!
//! A printer with WiFi and no cable leaves the factory off the shop's network altogether: it
//! broadcasts a WiFi of its own. The device joins it for a moment, gives the printer the shop's WiFi
//! and lets it restart ([`set_up_wifi_printer`]); it is then found and registered on the shop's
//! network, by its MAC where its maker's protocol gives it, else by its address.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::access_point::{AccessPointPlan, PrinterVisit};
use super::sweep::{self, accepting_connections};
use super::{epson, hiflying};
use super::settings_protocol::{self, SettingsProtocol};
use super::{xprinter, zywell};
use super::LocalNetworkAccess;
use crate::protocol::PrinterInfo;
use crate::registry::DeviceRegistry;
use crate::{PeripheralError, Result, ESCPOS_NETWORK_PORT};

/// A brand whose printers the app can set up, by the id the page sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Brand {
    /// Iggual thermal printers, whose Ethernet board is a Zywell module.
    Iggual,
    /// Xprinter thermal printers with an Ethernet port.
    Xprinter,
    /// The Iggual TP EASY 80 WiFi, whose WiFi board is a Hi-Flying module.
    IggualWifi,
    /// The Epson TM-m30III with WiFi, set up through Epson's WebAPI.
    EpsonWifi,
}

impl Brand {
    const ALL: [Self; 4] = [Self::Iggual, Self::Xprinter, Self::IggualWifi, Self::EpsonWifi];

    /// How the brand is written on screen and in the name of a printer set up.
    fn name(self) -> &'static str {
        match self {
            Self::Iggual => "Iggual",
            Self::Xprinter => "Xprinter",
            Self::IggualWifi => "Iggual WiFi",
            Self::EpsonWifi => "Epson WiFi",
        }
    }

    /// Whether its printers leave the factory off the shop's network, on a WiFi of their own that
    /// the device has to join to give them the shop's.
    fn on_its_own_wifi(self) -> bool {
        matches!(self, Self::IggualWifi | Self::EpsonWifi)
    }

    /// Whether its printer's own network has no factory password: the person reads it off the
    /// printer.
    fn needs_printer_password(self) -> bool {
        matches!(self, Self::EpsonWifi)
    }

    /// The protocol that finds its printers on the cable and switches them to automatic.
    fn wired_protocol(self) -> Option<&'static SettingsProtocol> {
        match self {
            Self::Iggual => Some(&zywell::PROTOCOL),
            Self::Xprinter => Some(&xprinter::PROTOCOL),
            Self::IggualWifi | Self::EpsonWifi => None,
        }
    }
}

/// A brand as the screen lists it: `wifi`, its printers are given the shop's WiFi instead of being
/// searched for; `needs_printer_password`, the set-up needs `printer.password`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrandInfo {
    pub id: Brand,
    pub name: &'static str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wifi: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub needs_printer_password: bool,
}

/// The brands the app can set up: the only ones the screen offers. A printer on a WiFi of its own
/// only on a device that can join that WiFi (`joins_printer_wifi`).
pub fn brands(joins_printer_wifi: bool) -> Vec<BrandInfo> {
    Brand::ALL
        .iter()
        .filter(|brand| joins_printer_wifi || !brand.on_its_own_wifi())
        .map(|&brand| BrandInfo {
            id: brand,
            name: brand.name(),
            wifi: brand.on_its_own_wifi(),
            needs_printer_password: brand.needs_printer_password(),
        })
        .collect()
}

/// A printer that answered the question for printers to set up: its MAC, the address it answered
/// from and whether it already takes its address from the router.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrinterToSetUp {
    pub mac: String,
    pub ip: String,
    pub automatic: bool,
}

/// The printers of `brand` that answer, even at their factory address on another network. An empty
/// list is the honest answer when none does.
pub async fn find_printers_to_set_up(
    brand: Brand,
    access: LocalNetworkAccess,
) -> Result<Vec<PrinterToSetUp>> {
    Setup::of(brand).find(access).await
}

/// Switches the printer of `brand` with `mac` to take its address from the router, waits for it to
/// come back and registers it there by its MAC. Answers it as the scan would have.
pub async fn set_up_network_printer(
    registry: &DeviceRegistry,
    brand: Brand,
    mac: &str,
) -> Result<PrinterInfo> {
    Setup::of(brand).set_up(registry, mac).await
}

/// The shop's WiFi a printer is given. The key goes to the printer and nowhere else: never into a
/// log or an error.
pub struct ShopWifi {
    pub ssid: String,
    pub key: String,
}

/// The printer's own network as the person reads it off its configuration sheet, when its factory
/// values do not work: each one given replaces its factory value. Its key goes to the printer's
/// network and nowhere else.
pub struct PrinterNetwork {
    pub ssid: Option<String>,
    pub key: Option<String>,
    pub address: Option<String>,
}

/// Where the set-up of a printer on a WiFi of its own is, for the screen to say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupStep {
    /// Joining the printer's own network: the system may ask the person first.
    Connecting,
    /// The printer took the settings and restarts: it is awaited on the shop's network.
    Searching,
}

/// Gives the printer of `brand`, out of the box on a WiFi of its own, the shop's `wifi`: `join`
/// joins the printer's network, does what the plan says there and answers what the printer said
/// to each datagram. Then waits for the printer on the shop's network and registers it there by
/// its MAC, answering it as [`set_up_network_printer`] does. `step` hears where it is.
pub async fn set_up_wifi_printer<J, F>(
    registry: &DeviceRegistry,
    brand: Brand,
    wifi: &ShopWifi,
    printer: &PrinterNetwork,
    access: LocalNetworkAccess,
    join: J,
    step: impl Fn(SetupStep),
) -> Result<PrinterInfo>
where
    J: FnOnce(AccessPointPlan) -> F,
    F: Future<Output = Result<PrinterVisit>>,
{
    Setup::of(brand).give_wifi(registry, wifi, printer, access, join, step).await
}

/// How long a printer gets to answer a question, and to come back after restarting with new
/// settings.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Patience {
    pub(crate) answer: Duration,
    pub(crate) comeback: Duration,
}

/// Where a brand's printers are asked and how long they get to answer and to come back. A printer
/// found by the sweep answers on the target's port; `sweep_to` names the addresses swept, every
/// host of the device's networks when `None`.
struct Setup {
    brand: Brand,
    target: SocketAddr,
    patience: Patience,
    sweep_to: Option<Vec<SocketAddr>>,
}

impl Setup {
    fn of(brand: Brand) -> Self {
        let (target, patience) = match brand {
            Brand::Iggual => (zywell::SETUP_TARGET, settings_protocol::PATIENCE),
            Brand::Xprinter => (xprinter::NETWORK_TARGET, settings_protocol::PATIENCE),
            Brand::IggualWifi => (hiflying::NETWORK_TARGET, hiflying::PATIENCE),
            Brand::EpsonWifi => {
                (SocketAddr::from((Ipv4Addr::UNSPECIFIED, ESCPOS_NETWORK_PORT)), epson::PATIENCE)
            }
        };
        Self { brand, target, patience, sweep_to: None }
    }

    fn swept(&self) -> Vec<SocketAddr> {
        self.sweep_to.clone().unwrap_or_else(|| {
            let port = self.target.port();
            let hosts = sweep::sweep_targets(&sweep::local_subnet_prefixes());
            hosts.iter().filter_map(|ip| format!("{ip}:{port}").parse().ok()).collect()
        })
    }

    /// Without the local network nothing there can answer, and an empty list would read as «no
    /// printer here»: the search says which permission is missing instead.
    async fn find(&self, access: LocalNetworkAccess) -> Result<Vec<PrinterToSetUp>> {
        if let LocalNetworkAccess::Denied { permission } = access {
            return Err(PeripheralError::LocalNetworkPermissionDenied(permission));
        }
        match self.brand.wired_protocol() {
            Some(protocol) => protocol.find_to_set_up(self.target, self.patience.answer).await,
            // Out of the box it is on a WiFi of its own: nothing of it answers here.
            None => Ok(Vec::new()),
        }
    }

    async fn give_wifi<J, F>(
        &self,
        registry: &DeviceRegistry,
        wifi: &ShopWifi,
        printer: &PrinterNetwork,
        access: LocalNetworkAccess,
        join: J,
        step: impl Fn(SetupStep),
    ) -> Result<PrinterInfo>
    where
        J: FnOnce(AccessPointPlan) -> F,
        F: Future<Output = Result<PrinterVisit>>,
    {
        let plan = match self.brand {
            Brand::IggualWifi => hiflying::access_point_plan(&wifi.ssid, &wifi.key, printer),
            Brand::EpsonWifi => epson::access_point_plan(wifi, printer)?,
            Brand::Iggual | Brand::Xprinter => {
                let name = self.brand.name();
                return Err(PeripheralError::InvalidPayload(format!("{name} is not given a WiFi")));
            }
        };
        if let Some(address) = &printer.address {
            address.parse::<std::net::Ipv4Addr>().map_err(|_| {
                PeripheralError::InvalidPayload(format!("{address} is not the address of a printer"))
            })?;
        }
        if let LocalNetworkAccess::Denied { permission } = access {
            return Err(PeripheralError::LocalNetworkPermissionDenied(permission));
        }
        step(SetupStep::Connecting);
        // Swept while the device is still on the shop's network: what answers there now is not the
        // printer.
        let shop = match self.brand {
            Brand::EpsonWifi => {
                let swept = self.swept();
                Some((swept.clone(), accepting_connections(swept).await))
            }
            _ => None,
        };
        let visit = join(plan).await?;
        let Some((swept, before)) = shop else {
            let mac = hiflying::module_mac(&visit.answers)?;
            step(SetupStep::Searching);
            return self.set_up(registry, &mac).await;
        };
        epson::settings_taken(&visit)?;
        step(SetupStep::Searching);
        let at = epson::await_new_printer(&swept, &before, self.patience).await?;
        register(registry, self.brand, &at.ip().to_string(), None)
    }

    async fn set_up(&self, registry: &DeviceRegistry, mac: &str) -> Result<PrinterInfo> {
        let printer = match (self.brand.wired_protocol(), self.brand) {
            (Some(protocol), _) => protocol.switch_to_automatic_at(self.target, mac, self.patience).await?,
            (None, Brand::IggualWifi) => hiflying::await_on_network(self.target, mac, self.patience).await?,
            _ => {
                let name = self.brand.name();
                return Err(PeripheralError::InvalidPayload(format!("{name} is not set up by a MAC")));
            }
        };
        register(registry, self.brand, &printer.ip, Some(&printer.mac))
    }
}

/// Registers the printer of `brand` set up at its new address `ip`, by its MAC when it is known.
fn register(
    registry: &DeviceRegistry,
    brand: Brand,
    ip: &str,
    mac: Option<&str>,
) -> Result<PrinterInfo> {
    let name = format!("{} ({ip})", brand.name());
    registry.register(mac, ip, ESCPOS_NETWORK_PORT, &name, "network")?;
    Ok(PrinterInfo {
        id: format!("network:{ip}:{ESCPOS_NETWORK_PORT}"),
        name,
        kind: "network".into(),
        category: crate::protocol::default_printer_category(),
        status: "ready".into(),
        paper_width: 80,
        mac: mac.map(str::to_owned),
        vendor: None,
        model: None,
        hostname: None,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use serde_json::json;

    use super::*;
    use crate::test_support::{
        bytes, hiflying_module, module_answering, module_with_settings, temp_registry,
        zywell_module_answering, zywell_module_with_settings, AfterSave, FACTORY_REPLY, IGGUAL_MAC,
        IGGUAL_REPLY, WIFI_MODULE_ANSWER, WIFI_PRINTER_MAC, XPRINTER_FACTORY_REPLY,
        XPRINTER_HEADERS, XPRINTER_MAC,
    };

    const QUICK: Patience =
        Patience { answer: Duration::from_millis(100), comeback: Duration::from_secs(3) };

    fn iggual_at(target: SocketAddr) -> Setup {
        Setup { brand: Brand::Iggual, target, patience: QUICK, sweep_to: None }
    }

    fn iggual_wifi_at(target: SocketAddr) -> Setup {
        Setup { brand: Brand::IggualWifi, target, patience: QUICK, sweep_to: None }
    }

    /// A port on loopback nothing answers at.
    const NETWORK_NOBODY_LISTENS_ON: SocketAddr =
        SocketAddr::V4(std::net::SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 9));

    fn coming_back_in_automatic() -> AfterSave {
        AfterSave {
            restart: Duration::from_millis(300),
            answer: Some(IGGUAL_REPLY.to_vec()),
            loses_first_question: false,
        }
    }

    #[test]
    fn the_screen_is_offered_only_the_brands_the_app_can_set_up() {
        let offered = serde_json::to_value(brands(false)).unwrap();

        assert_eq!(
            offered,
            json!([{ "id": "iggual", "name": "Iggual" }, { "id": "xprinter", "name": "Xprinter" }])
        );
    }

    #[test]
    fn a_device_that_joins_a_printer_wifi_is_offered_the_wifi_printers_too() {
        let offered = serde_json::to_value(brands(true)).unwrap();

        assert_eq!(
            offered,
            json!([
                { "id": "iggual", "name": "Iggual" },
                { "id": "xprinter", "name": "Xprinter" },
                { "id": "iggual_wifi", "name": "Iggual WiFi", "wifi": true },
                { "id": "epson_wifi", "name": "Epson WiFi", "wifi": true, "needs_printer_password": true },
            ])
        );
    }

    #[test]
    fn the_page_names_a_brand_by_its_id() {
        assert_eq!(serde_json::from_value::<Brand>(json!("iggual")).unwrap(), Brand::Iggual);
        let wifi = serde_json::from_value::<Brand>(json!("iggual_wifi")).unwrap();
        assert_eq!(wifi, Brand::IggualWifi);
        let xprinter = serde_json::from_value::<Brand>(json!("xprinter")).unwrap();
        assert_eq!(xprinter, Brand::Xprinter);
        let epson = serde_json::from_value::<Brand>(json!("epson_wifi")).unwrap();
        assert_eq!(epson, Brand::EpsonWifi);
        let unknown = serde_json::from_value::<Brand>(json!("epson"));
        assert!(unknown.is_err(), "a brand the app cannot set up: {unknown:?}");
    }

    #[test]
    fn a_printer_to_set_up_reaches_the_page_with_its_mac_address_and_mode() {
        let printer =
            PrinterToSetUp { mac: IGGUAL_MAC.into(), ip: "192.168.1.100".into(), automatic: false };

        assert_eq!(
            serde_json::to_value(printer).unwrap(),
            json!({ "mac": IGGUAL_MAC, "ip": "192.168.1.100", "automatic": false })
        );
    }

    #[test]
    fn an_iggual_is_asked_by_the_limited_broadcast_and_given_time_to_come_back() {
        // At its factory address an Iggual answers only the limited broadcast, and it comes back
        // from its restart with the router's address in about 8 s.
        let setup = Setup::of(Brand::Iggual);

        assert_eq!(setup.brand, Brand::Iggual);
        assert_eq!(setup.target.to_string(), "255.255.255.255:1460");
        assert_eq!(setup.patience.answer, super::super::ANNOUNCE_WINDOW);
        assert_eq!(setup.patience.comeback, Duration::from_secs(30));
    }

    #[test]
    fn an_xprinter_is_asked_on_its_port_by_the_limited_broadcast_and_given_time_to_come_back() {
        let setup = Setup::of(Brand::Xprinter);

        assert_eq!(setup.target.to_string(), "255.255.255.255:9000");
        assert_eq!(setup.patience.answer, super::super::ANNOUNCE_WINDOW);
        assert_eq!(setup.patience.comeback, Duration::from_secs(30));
    }

    fn xprinter_at(target: SocketAddr) -> Setup {
        Setup { brand: Brand::Xprinter, target, patience: QUICK, sweep_to: None }
    }

    #[tokio::test]
    async fn the_xprinters_are_found_through_their_own_protocol() {
        let module = module_answering(XPRINTER_HEADERS, bytes(XPRINTER_FACTORY_REPLY)).await;

        let found = xprinter_at(module).find(LocalNetworkAccess::Granted).await.unwrap();

        let at_factory =
            PrinterToSetUp { mac: XPRINTER_MAC.into(), ip: "127.0.0.1".into(), automatic: false };
        assert_eq!(found, [at_factory]);
    }

    #[tokio::test]
    async fn an_xprinter_set_up_is_registered_by_its_mac_under_its_brand() {
        let registry = temp_registry("setup-xprinter");
        let mut back = bytes(XPRINTER_FACTORY_REPLY);
        back[33] = 1;
        let after_save = AfterSave { answer: Some(back), ..coming_back_in_automatic() };
        let module =
            module_with_settings(XPRINTER_HEADERS, bytes(XPRINTER_FACTORY_REPLY), after_save).await;

        let printer = xprinter_at(module.address).set_up(&registry, XPRINTER_MAC).await.unwrap();

        assert_eq!(module.saves().len(), 1, "it was switched to automatic once");
        assert_eq!(printer.name, "Xprinter (127.0.0.1)");
        assert_eq!(printer.mac.as_deref(), Some(XPRINTER_MAC));
        assert!(registry.get(XPRINTER_MAC).is_some(), "not registered by its MAC");
    }

    #[test]
    fn an_iggual_wifi_is_awaited_on_the_shop_network_by_the_limited_broadcast() {
        // It joins the shop's WiFi 20 to 40 s after its restart.
        let setup = Setup::of(Brand::IggualWifi);

        assert_eq!(setup.target.to_string(), "255.255.255.255:48899");
        assert_eq!(setup.patience.comeback, Duration::from_secs(60));
    }

    #[tokio::test]
    async fn a_wifi_printer_out_of_the_box_answers_no_search_on_the_device_network() {
        // It is on a network of its own until it is given the shop's WiFi.
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::ZERO).await;
        let started = std::time::Instant::now();

        let found = iggual_wifi_at(module.address).find(LocalNetworkAccess::Granted).await.unwrap();

        assert!(found.is_empty(), "{found:?}");
        assert_eq!(module.greetings(), 0, "the network was asked");
        assert!(started.elapsed() < QUICK.answer, "the person waited for answers");
    }

    #[tokio::test]
    async fn an_iggual_wifi_on_the_shop_network_is_registered_by_its_mac() {
        let registry = temp_registry("setup-wifi-registered");
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::ZERO).await;

        let printer = iggual_wifi_at(module.address).set_up(&registry, WIFI_PRINTER_MAC).await.unwrap();

        assert_eq!(printer.id, "network:127.0.0.1:9100");
        assert_eq!(printer.name, "Iggual WiFi (127.0.0.1)");
        assert_eq!(printer.mac.as_deref(), Some(WIFI_PRINTER_MAC));
        assert!(registry.get(WIFI_PRINTER_MAC).is_some(), "not registered by its MAC");
    }

    // ── Giving a printer on a WiFi of its own the shop's ─────────────────────────────────────

    fn factory() -> PrinterNetwork {
        PrinterNetwork { ssid: None, key: None, address: None }
    }

    #[tokio::test]
    async fn an_address_given_by_hand_that_is_not_an_address_joins_no_network() {
        let registry = temp_registry("wifi-bad-address");
        let joined = Cell::new(false);
        let join = |_| {
            joined.set(true);
            std::future::ready(Ok(PrinterVisit::default()))
        };
        let by_hand = PrinterNetwork { address: Some("impresora.local".into()), ..factory() };

        let outcome = iggual_wifi_at(NETWORK_NOBODY_LISTENS_ON)
            .give_wifi(&registry, &shop_wifi(), &by_hand, LocalNetworkAccess::Granted, join, |_| ())
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("invalid_payload"));
        assert!(!joined.get(), "the printer's network was joined anyway");
    }

    #[tokio::test]
    async fn an_address_given_by_hand_is_where_the_printer_is_spoken_to() {
        let registry = temp_registry("wifi-address-by-hand");
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::ZERO).await;
        let mut visited = None;
        let join = |plan: AccessPointPlan| {
            visited = Some(serde_json::to_value(plan).unwrap());
            std::future::ready(Ok(said(&[Some(WIFI_MODULE_ANSWER)])))
        };
        let by_hand = PrinterNetwork { address: Some("192.168.4.1".into()), ..factory() };

        iggual_wifi_at(module.address)
            .give_wifi(&registry, &shop_wifi(), &by_hand, LocalNetworkAccess::Granted, join, |_| ())
            .await
            .unwrap();

        assert_eq!(visited.expect("not joined")["module"]["host"], "192.168.4.1");
    }

    #[tokio::test]
    async fn a_printer_of_another_family_says_so_and_registers_nothing() {
        let registry = temp_registry("wifi-other-family");
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::ZERO).await;
        let join = |_| std::future::ready(Ok(said(&[Some("+ERR=-1"), None, None])));

        let outcome = iggual_wifi_at(module.address)
            .give_wifi(&registry, &shop_wifi(), &factory(), LocalNetworkAccess::Granted, join, |_| ())
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("printer_not_supported"));
        assert!(registry.get_all().is_empty());
    }

    fn shop_wifi() -> ShopWifi {
        ShopWifi { ssid: "Bar Pepe".into(), key: "clave-del-bar".into() }
    }

    fn said(answers: &[Option<&str>]) -> PrinterVisit {
        PrinterVisit { page: None, answers: answers.iter().map(|answer| answer.map(str::to_owned)).collect() }
    }

    #[tokio::test]
    async fn an_iggual_wifi_given_the_shop_wifi_is_registered_where_it_appears() {
        let registry = temp_registry("wifi-given");
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::from_millis(200)).await;
        let (steps, mut visited) = (RefCell::new(Vec::new()), None);
        let join = |plan: AccessPointPlan| {
            visited = Some(serde_json::to_value(plan).unwrap());
            std::future::ready(Ok(said(&[Some("0.0.0.0,A4B039F38318,WF-B30D"), None, Some("+ok")])))
        };
        let step = |step| steps.borrow_mut().push(step);

        let printer = iggual_wifi_at(module.address)
            .give_wifi(&registry, &shop_wifi(), &factory(), LocalNetworkAccess::Granted, join, step)
            .await
            .unwrap();

        let visited = visited.expect("the printer's network was not joined");
        assert_eq!(visited["ssid"], "Printer");
        let body = visited["form"]["body"].as_str().unwrap();
        assert!(body.starts_with("wifi_ssid=Bar+Pepe&wifi_key=clave-del-bar&"), "{body}");
        assert_eq!(*steps.borrow(), [SetupStep::Connecting, SetupStep::Searching]);
        assert_eq!(printer.name, "Iggual WiFi (127.0.0.1)");
        assert_eq!(printer.mac.as_deref(), Some(WIFI_PRINTER_MAC));
        let device = registry.get(WIFI_PRINTER_MAC).expect("registered by its MAC");
        assert_eq!((device.ip.as_str(), device.port), ("127.0.0.1", 9100));
    }

    #[tokio::test]
    async fn without_the_printer_network_the_set_up_says_so_and_registers_nothing() {
        // Not in range, not reset to its factory settings, or the person said no to joining it.
        let registry = temp_registry("wifi-no-network");
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::ZERO).await;
        let steps = RefCell::new(Vec::new());
        let join = |_| {
            let unavailable = PeripheralError::PrinterNetworkUnavailable("not found".into());
            std::future::ready(Err(unavailable))
        };

        let outcome = iggual_wifi_at(module.address)
            .give_wifi(&registry, &shop_wifi(), &factory(), LocalNetworkAccess::Granted, join, |step| {
                steps.borrow_mut().push(step)
            })
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("printer_network_unavailable"));
        assert_eq!(*steps.borrow(), [SetupStep::Connecting]);
        assert_eq!(module.greetings(), 0, "the shop's network was searched");
        assert!(registry.get_all().is_empty());
    }

    #[tokio::test]
    async fn a_printer_that_does_not_answer_on_its_own_network_did_not_take_its_settings() {
        let registry = temp_registry("wifi-no-answer");
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::ZERO).await;
        let join = |_| std::future::ready(Ok(said(&[None, None, None])));

        let outcome = iggual_wifi_at(module.address)
            .give_wifi(&registry, &shop_wifi(), &factory(), LocalNetworkAccess::Granted, join, |_| ())
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("printer_settings_not_saved"));
        assert_eq!(module.greetings(), 0, "the shop's network was searched");
        assert!(registry.get_all().is_empty());
    }

    #[tokio::test]
    async fn a_printer_that_never_appears_on_the_shop_network_is_unreachable() {
        // A wrong key, or a network the printer cannot join.
        let registry = temp_registry("wifi-never-there");
        let module = hiflying_module(WIFI_MODULE_ANSWER, Duration::from_secs(60)).await;
        let join = |_| std::future::ready(Ok(said(&[Some(WIFI_MODULE_ANSWER)])));

        let outcome = iggual_wifi_at(module.address)
            .give_wifi(&registry, &shop_wifi(), &factory(), LocalNetworkAccess::Granted, join, |_| ())
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("printer_unreachable"));
        assert!(module.greetings() > 0, "the shop's network was not searched");
        assert!(registry.get_all().is_empty());
    }

    #[tokio::test]
    async fn without_the_local_network_no_printer_network_is_joined() {
        let registry = temp_registry("wifi-denied");
        let denied = LocalNetworkAccess::Denied {
            permission: "android.permission.ACCESS_LOCAL_NETWORK".into(),
        };
        let joined = Cell::new(false);
        let join = |_| {
            joined.set(true);
            std::future::ready(Ok(PrinterVisit::default()))
        };

        let outcome = iggual_wifi_at(NETWORK_NOBODY_LISTENS_ON)
            .give_wifi(&registry, &shop_wifi(), &factory(), denied, join, |_| ())
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("local_network_permission_denied"));
        assert!(!joined.get(), "the printer's network was joined anyway");
    }

    #[tokio::test]
    async fn a_printer_on_the_shop_cable_is_not_given_a_wifi() {
        let registry = temp_registry("wifi-wired");
        let joined = Cell::new(false);
        let join = |_| {
            joined.set(true);
            std::future::ready(Ok(PrinterVisit::default()))
        };

        let outcome = iggual_at(NETWORK_NOBODY_LISTENS_ON)
            .give_wifi(&registry, &shop_wifi(), &factory(), LocalNetworkAccess::Granted, join, |_| ())
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("invalid_payload"));
        assert!(!joined.get(), "a printer on the cable was sent a WiFi");
    }

    // ── The Epson TM-m30III WiFi ─────────────────────────────────────────────────────────────

    #[test]
    fn an_epson_is_looked_for_on_the_printing_port_and_given_about_a_minute() {
        let setup = Setup::of(Brand::EpsonWifi);

        assert_eq!(setup.target.port(), 9100);
        assert_eq!(setup.patience.comeback, Duration::from_secs(60));
    }

    /// An Epson whose sweep sees `already_there` and, once its network is left, the printer at
    /// `printer_at`.
    fn epson_sweeping(already_there: SocketAddr, printer_at: SocketAddr) -> Setup {
        let sweep_to = Some(vec![already_there, printer_at]);
        Setup { brand: Brand::EpsonWifi, target: printer_at, patience: QUICK, sweep_to }
    }

    fn with_password() -> PrinterNetwork {
        PrinterNetwork { key: Some("X6ZG012345".into()), ..factory() }
    }

    fn answered(page: &str) -> PrinterVisit {
        PrinterVisit { page: Some(page.into()), answers: Vec::new() }
    }

    async fn free_port() -> SocketAddr {
        tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap()
    }

    /// Starts listening at `at` a moment after it is called, as the printer does once reset.
    fn starts_listening(at: SocketAddr) {
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let listening = tokio::net::TcpListener::bind(at).await.unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
            drop(listening);
        });
    }

    #[tokio::test]
    async fn an_epson_given_the_shop_wifi_is_registered_where_it_starts_listening() {
        let registry = temp_registry("epson-given");
        let other_printer = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let printer_at = free_port().await;
        let (steps, mut visited) = (RefCell::new(Vec::new()), None);
        let join = |plan: AccessPointPlan| {
            visited = Some(serde_json::to_value(plan).unwrap());
            starts_listening(printer_at);
            std::future::ready(Ok(answered(r#"{"result":"success"}"#)))
        };
        let step = |step| steps.borrow_mut().push(step);
        let started = std::time::Instant::now();

        let printer = epson_sweeping(other_printer.local_addr().unwrap(), printer_at)
            .give_wifi(&registry, &shop_wifi(), &with_password(), LocalNetworkAccess::Granted, join, step)
            .await
            .unwrap();

        assert_eq!(visited.expect("not joined")["ssid"], "DIRECT-TM-m30III-");
        assert_eq!(*steps.borrow(), [SetupStep::Connecting, SetupStep::Searching]);
        assert_eq!(printer.id, "network:127.0.0.1:9100");
        assert_eq!(printer.name, "Epson WiFi (127.0.0.1)");
        assert_eq!(printer.mac, None, "Epson documents no way to read it");
        assert!(registry.get("network:127.0.0.1:9100").is_some(), "not registered by its address");
        // Both answer on loopback: only the one that started listening after the join is it.
        assert!(started.elapsed() >= Duration::from_millis(200), "took the printer already there");
    }

    #[tokio::test]
    async fn an_epson_that_does_not_answer_success_is_not_supported_and_not_waited_for() {
        let registry = temp_registry("epson-other-answer");
        let (other_printer, printer_at) = (free_port().await, free_port().await);
        let steps = RefCell::new(Vec::new());
        let join = |_| std::future::ready(Ok(answered(r#"{"result":"ERROR"}"#)));

        let outcome = epson_sweeping(other_printer, printer_at)
            .give_wifi(&registry, &shop_wifi(), &with_password(), LocalNetworkAccess::Granted, join, |step| {
                steps.borrow_mut().push(step)
            })
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("printer_not_supported"));
        assert_eq!(*steps.borrow(), [SetupStep::Connecting]);
        assert!(registry.get_all().is_empty());
    }

    #[tokio::test]
    async fn an_epson_without_its_password_joins_no_network() {
        let registry = temp_registry("epson-no-password");
        let joined = Cell::new(false);
        let join = |_| {
            joined.set(true);
            std::future::ready(Ok(PrinterVisit::default()))
        };

        let outcome = epson_sweeping(NETWORK_NOBODY_LISTENS_ON, NETWORK_NOBODY_LISTENS_ON)
            .give_wifi(&registry, &shop_wifi(), &factory(), LocalNetworkAccess::Granted, join, |_| ())
            .await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("invalid_payload"));
        assert!(!joined.get(), "the printer's network was joined anyway");
    }

    #[tokio::test]
    async fn an_epson_is_not_set_up_by_a_mac() {
        let registry = temp_registry("epson-by-mac");

        let outcome = set_up_network_printer(&registry, Brand::EpsonWifi, WIFI_PRINTER_MAC).await;

        assert_eq!(outcome.err().map(|e| e.code()), Some("invalid_payload"));
    }

    #[test]
    fn the_steps_reach_the_screen_by_their_keys() {
        let steps = serde_json::to_value([SetupStep::Connecting, SetupStep::Searching]).unwrap();

        assert_eq!(steps, json!(["connecting", "searching"]));
    }

    #[tokio::test]
    async fn the_printers_of_a_brand_are_found_through_its_protocol() {
        let module = zywell_module_answering(bytes(FACTORY_REPLY)).await;
        let started = std::time::Instant::now();

        let found = iggual_at(module).find(LocalNetworkAccess::Granted).await.unwrap();

        let at_factory =
            PrinterToSetUp { mac: IGGUAL_MAC.into(), ip: "127.0.0.1".into(), automatic: false };
        assert_eq!(found, [at_factory]);
        // The person waits for the answers, not for a restart.
        assert!(started.elapsed() < QUICK.comeback, "took {:?}", started.elapsed());
    }

    #[tokio::test]
    async fn without_the_local_network_the_search_names_the_missing_permission() {
        let module =
            zywell_module_with_settings(bytes(FACTORY_REPLY), coming_back_in_automatic()).await;
        let denied = LocalNetworkAccess::Denied {
            permission: "android.permission.ACCESS_LOCAL_NETWORK".into(),
        };

        let outcome = iggual_at(module.address).find(denied).await;

        let error = outcome.unwrap_err();
        assert_eq!(error.code(), "local_network_permission_denied");
        assert!(error.to_string().contains("ACCESS_LOCAL_NETWORK"), "{error}");
        assert_eq!(module.questions(), 0, "the network was asked anyway");
    }

    #[tokio::test]
    async fn an_iggual_set_up_is_registered_by_its_mac_where_it_came_back() {
        let registry = temp_registry("setup-registered");
        let module =
            zywell_module_with_settings(bytes(FACTORY_REPLY), coming_back_in_automatic()).await;

        let printer = iggual_at(module.address).set_up(&registry, IGGUAL_MAC).await.unwrap();

        assert_eq!(module.saves().len(), 1, "it was switched to automatic once");
        assert_eq!(printer.id, "network:127.0.0.1:9100");
        assert_eq!(printer.mac.as_deref(), Some(IGGUAL_MAC));
        let device = registry.get(IGGUAL_MAC).expect("registered by its MAC");
        assert_eq!((device.ip.as_str(), device.port), ("127.0.0.1", 9100));
        assert_eq!(registry.get_all().len(), 1);
    }

    #[tokio::test]
    async fn a_printer_that_does_not_come_back_is_unreachable_and_not_registered() {
        let registry = temp_registry("setup-never-back");
        let never_back = AfterSave { answer: None, ..coming_back_in_automatic() };
        let module = zywell_module_with_settings(bytes(FACTORY_REPLY), never_back).await;

        let outcome = iggual_at(module.address).set_up(&registry, IGGUAL_MAC).await;

        assert_eq!(outcome.unwrap_err().code(), "printer_unreachable");
        assert!(registry.get_all().is_empty(), "a printer that is not there was registered");
    }

    #[test]
    fn a_printer_set_up_is_listed_as_the_scan_lists_a_network_printer() {
        let registry = temp_registry("setup-listed");

        let printer = register(&registry, Brand::Iggual, "192.168.100.174", Some(IGGUAL_MAC)).unwrap();

        assert_eq!(printer.id, "network:192.168.100.174:9100");
        assert_eq!(printer.name, "Iggual (192.168.100.174)");
        assert_eq!((printer.kind.as_str(), printer.status.as_str()), ("network", "ready"));
        assert_eq!(printer.mac.as_deref(), Some(IGGUAL_MAC));
        let device = registry.get(IGGUAL_MAC).expect("registered by its MAC");
        assert_eq!(
            (device.name.as_str(), device.kind.as_str()),
            ("Iggual (192.168.100.174)", "network")
        );
    }

    #[test]
    fn a_printer_known_by_its_new_address_keeps_its_role_under_its_mac() {
        let registry = temp_registry("setup-by-address");
        registry.register(None, "192.168.100.174", 9100, "Kitchen", "network").unwrap();
        registry.set_role("network:192.168.100.174:9100", "kitchen").unwrap();

        register(&registry, Brand::Iggual, "192.168.100.174", Some(IGGUAL_MAC)).unwrap();

        let devices = registry.get_all();
        assert_eq!(devices.len(), 1, "{devices:?}");
        assert_eq!(devices[0].key, IGGUAL_MAC);
        assert_eq!(devices[0].role.as_deref(), Some("kitchen"));
    }

    #[test]
    fn a_printer_known_by_its_mac_moves_to_its_new_address_with_its_role() {
        let registry = temp_registry("setup-by-mac");
        registry.register(Some(IGGUAL_MAC), "192.168.1.100", 9100, "Bar", "network").unwrap();
        registry.set_role(IGGUAL_MAC, "bar").unwrap();

        register(&registry, Brand::Iggual, "192.168.100.174", Some(IGGUAL_MAC)).unwrap();

        let device = registry.get(IGGUAL_MAC).unwrap();
        assert_eq!(device.ip, "192.168.100.174");
        assert_eq!(device.previous_ips, ["192.168.1.100"]);
        assert_eq!(device.role.as_deref(), Some("bar"));
        assert_eq!(registry.get_all().len(), 1);
    }
}
