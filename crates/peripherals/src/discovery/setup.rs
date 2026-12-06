//! Setting up a network printer straight out of the box. It leaves the factory at a fixed address
//! that is rarely the shop's, so the app cannot reach it to print. Its maker's protocol still finds
//! it there, even on another network, and switches it to take its address from the router; once it
//! comes back at that address it is registered by its MAC, ready to be given its role.
//!
//! One brand, one protocol module with those two steps. Only the brands listed here are offered.

use std::net::SocketAddr;

use serde::{Deserialize, Serialize};

use super::zywell::{self, Patience};
use super::{AnnouncedPrinter, LocalNetworkAccess};
use crate::protocol::PrinterInfo;
use crate::registry::DeviceRegistry;
use crate::{PeripheralError, Result, ESCPOS_NETWORK_PORT};

/// A brand whose printers the app can set up, by the id the page sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Brand {
    /// Iggual thermal printers, whose Ethernet board is a Zywell module.
    Iggual,
}

impl Brand {
    const ALL: [Self; 1] = [Self::Iggual];

    /// How the brand is written on screen and in the name of a printer set up.
    fn name(self) -> &'static str {
        match self {
            Self::Iggual => "Iggual",
        }
    }
}

/// A brand as the screen lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BrandInfo {
    pub id: Brand,
    pub name: &'static str,
}

/// The brands the app can set up: the only ones the screen offers.
pub fn brands() -> Vec<BrandInfo> {
    Brand::ALL.iter().map(|&brand| BrandInfo { id: brand, name: brand.name() }).collect()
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

/// Where a brand's printers are asked and how long they get to answer and to come back.
struct Setup {
    brand: Brand,
    target: SocketAddr,
    patience: Patience,
}

impl Setup {
    fn of(brand: Brand) -> Self {
        match brand {
            Brand::Iggual => {
                Self { brand, target: zywell::SETUP_TARGET, patience: zywell::PATIENCE }
            }
        }
    }

    /// Without the local network nothing there can answer, and an empty list would read as «no
    /// printer here»: the search says which permission is missing instead.
    async fn find(&self, access: LocalNetworkAccess) -> Result<Vec<PrinterToSetUp>> {
        if let LocalNetworkAccess::Denied { permission } = access {
            return Err(PeripheralError::LocalNetworkPermissionDenied(permission));
        }
        match self.brand {
            Brand::Iggual => zywell::find_to_set_up(self.target, self.patience.answer).await,
        }
    }

    async fn set_up(&self, registry: &DeviceRegistry, mac: &str) -> Result<PrinterInfo> {
        let printer = match self.brand {
            Brand::Iggual => {
                zywell::switch_to_automatic_at(self.target, mac, self.patience).await?
            }
        };
        register(registry, self.brand, &printer)
    }
}

/// Registers the printer of `brand` set up at its new address, by its MAC.
fn register(
    registry: &DeviceRegistry,
    brand: Brand,
    printer: &AnnouncedPrinter,
) -> Result<PrinterInfo> {
    let name = format!("{} ({})", brand.name(), printer.ip);
    registry.register(Some(&printer.mac), &printer.ip, ESCPOS_NETWORK_PORT, &name, "network")?;
    Ok(PrinterInfo {
        id: format!("network:{}:{ESCPOS_NETWORK_PORT}", printer.ip),
        name,
        kind: "network".into(),
        category: crate::protocol::default_printer_category(),
        status: "ready".into(),
        paper_width: 80,
        mac: Some(printer.mac.clone()),
        vendor: None,
        model: None,
        hostname: None,
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::test_support::{
        bytes, temp_registry, zywell_module_answering, zywell_module_with_settings, AfterSave,
        FACTORY_REPLY, IGGUAL_MAC, IGGUAL_REPLY,
    };

    const QUICK: Patience =
        Patience { answer: Duration::from_millis(100), comeback: Duration::from_secs(3) };

    fn iggual_at(target: SocketAddr) -> Setup {
        Setup { brand: Brand::Iggual, target, patience: QUICK }
    }

    fn coming_back_in_automatic() -> AfterSave {
        AfterSave {
            restart: Duration::from_millis(300),
            answer: Some(IGGUAL_REPLY.to_vec()),
            loses_first_question: false,
        }
    }

    fn back_at(ip: &str) -> AnnouncedPrinter {
        AnnouncedPrinter { mac: IGGUAL_MAC.into(), ip: ip.into() }
    }

    #[test]
    fn the_screen_is_offered_only_the_brands_the_app_can_set_up() {
        let offered = serde_json::to_value(brands()).unwrap();

        assert_eq!(offered, json!([{ "id": "iggual", "name": "Iggual" }]));
    }

    #[test]
    fn the_page_names_a_brand_by_its_id() {
        assert_eq!(serde_json::from_value::<Brand>(json!("iggual")).unwrap(), Brand::Iggual);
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

        let printer = register(&registry, Brand::Iggual, &back_at("192.168.100.174")).unwrap();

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

        register(&registry, Brand::Iggual, &back_at("192.168.100.174")).unwrap();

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

        register(&registry, Brand::Iggual, &back_at("192.168.100.174")).unwrap();

        let device = registry.get(IGGUAL_MAC).unwrap();
        assert_eq!(device.ip, "192.168.100.174");
        assert_eq!(device.previous_ips, ["192.168.1.100"]);
        assert_eq!(device.role.as_deref(), Some("bar"));
        assert_eq!(registry.get_all().len(), 1);
    }
}
