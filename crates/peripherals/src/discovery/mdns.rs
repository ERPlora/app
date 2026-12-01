//! mDNS/Bonjour printer discovery: the printers that announce `_pdl-datastream._tcp` or
//! `_ipp._tcp` on the local network.

use std::collections::HashSet;
use std::time::Duration;

use crate::protocol::PrinterInfo;
use crate::{Result, ESCPOS_NETWORK_PORT};

const MDNS_BROWSE_WINDOW: Duration = Duration::from_millis(1500);
const MDNS_SERVICE_TYPES: [&str; 2] = ["_pdl-datastream._tcp.local.", "_ipp._tcp.local."];

/// mDNS/Bonjour discovery. On any error it returns an empty `Vec` instead of propagating it.
pub async fn discover_mdns() -> Result<Vec<PrinterInfo>> {
    // The `mdns-sd` daemon uses synchronous `flume` channels, so it runs on a blocking thread
    // rather than hogging the async runtime for the whole listening window.
    let result = tokio::task::spawn_blocking(browse_mdns_blocking).await;

    match result {
        Ok(printers) => Ok(printers),
        Err(e) => {
            tracing::error!("mDNS discovery failed (join): {e}");
            Ok(Vec::new())
        }
    }
}

/// The blocking half of mDNS: starts the daemon, browses the service types, listens for the window
/// and maps every `ServiceResolved` to a `PrinterInfo`. Never fails: on an error it logs and goes
/// on.
fn browse_mdns_blocking() -> Vec<PrinterInfo> {
    use mdns_sd::{ServiceDaemon, ServiceEvent};

    let mut printers: Vec<PrinterInfo> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("could not start the mDNS daemon: {e}");
            return printers;
        }
    };

    // The service type is kept next to its receiver: it is the ONLY thing that tells an office
    // printer (`_ipp._tcp`) from a thermal one.
    let mut receivers = Vec::new();
    for service_type in MDNS_SERVICE_TYPES {
        match daemon.browse(service_type) {
            Ok(rx) => receivers.push((service_type, rx)),
            Err(e) => tracing::debug!("could not browse {service_type}: {e}"),
        }
    }

    let deadline = std::time::Instant::now() + MDNS_BROWSE_WINDOW;
    loop {
        let now = std::time::Instant::now();
        if now >= deadline {
            break;
        }
        let remaining = deadline - now;

        // Poll every receiver with a short timeout until the window runs out.
        let mut progressed = false;
        for (service_type, rx) in &receivers {
            let slice = remaining.min(Duration::from_millis(100));
            match rx.recv_timeout(slice) {
                Ok(ServiceEvent::ServiceResolved(info)) => {
                    progressed = true;
                    if let Some(printer) = service_to_printer(&info, service_type) {
                        if seen_ids.insert(printer.id.clone()) {
                            tracing::debug!(
                                "mDNS printer found: {} ({})",
                                printer.name,
                                printer.id
                            );
                            printers.push(printer);
                        }
                    }
                }
                Ok(_) => {
                    progressed = true;
                }
                Err(_) => {
                    // This receiver timed out or disconnected: try the next one.
                }
            }
        }

        if !progressed {
            // Nothing pending: avoid a busy loop until the window runs out.
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    let _ = daemon.shutdown();
    printers
}

/// Maps a resolved `ServiceInfo` to a network `PrinterInfo`, with the maker and model the printer
/// announces in its TXT record. `None` when it has no address.
fn service_to_printer(info: &mdns_sd::ServiceInfo, service_type: &str) -> Option<PrinterInfo> {
    let ip = info.get_addresses().iter().next()?.to_string();
    let port = match info.get_port() {
        0 => ESCPOS_NETWORK_PORT,
        p => p,
    };
    // The name is the first segment of the full name.
    let fullname = info.get_fullname();
    let name = match fullname.split('.').next() {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => format!("mDNS Printer ({ip})"),
    };

    Some(PrinterInfo {
        id: format!("network:{ip}:{port}"),
        name,
        kind: "network".into(),
        category: category_for_service(service_type).to_string(),
        status: "ready".into(),
        paper_width: 80,
        mac: None,
        vendor: txt(info, "usb_MFG"),
        model: txt(info, "usb_MDL")
            .or_else(|| txt(info, "ty"))
            .or_else(|| txt(info, "product").and_then(|p| non_empty(p.trim_matches(['(', ')'])))),
        hostname: non_empty(info.get_hostname().trim_end_matches('.')),
    })
}

/// A TXT value of the Bonjour Printing spec, by key (its case is ignored); an empty one is none.
fn txt(info: &mdns_sd::ServiceInfo, key: &str) -> Option<String> {
    info.get_property_val_str(key).and_then(non_empty)
}

fn non_empty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// Classifies a printer by the mDNS service that announced it.
///
/// `_ipp._tcp` is published by office multifunction and AirPrint printers and by hardly any ESC/POS
/// thermal printer, so it is the only reliable sign of "A4". `_pdl-datastream._tcp` (raw printing
/// on 9100) is announced by **both families**, so it classifies nothing.
pub fn category_for_service(service_type: &str) -> &'static str {
    if service_type.starts_with("_ipp.") {
        crate::protocol::PRINTER_CATEGORY_A4
    } else {
        crate::protocol::PRINTER_CATEGORY_UNKNOWN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{PRINTER_CATEGORY_A4, PRINTER_CATEGORY_UNKNOWN};

    #[test]
    fn ipp_gives_away_an_office_printer() {
        assert_eq!(category_for_service("_ipp._tcp.local."), PRINTER_CATEGORY_A4);
    }

    /// A raw-printing announcement with these TXT keys, as a printer on the LAN would send it.
    fn announced(txt: &[(&str, &str)]) -> PrinterInfo {
        let info = mdns_sd::ServiceInfo::new(
            "_pdl-datastream._tcp.local.",
            "Caja",
            "EPSON1A2B3C.local.",
            "192.168.1.50",
            9100,
            txt,
        )
        .expect("a well-formed announcement");
        service_to_printer(&info, "_pdl-datastream._tcp.local.").expect("it has an address")
    }

    /// The Bonjour Printing spec's keys: `usb_MFG` and `usb_MDL` carry the maker and the model of
    /// the printer's IEEE 1284 device ID. The host name is kept as the printer announces it.
    #[test]
    fn a_printer_that_announces_its_maker_and_model_says_them() {
        let printer = announced(&[("usb_MFG", "EPSON"), ("usb_MDL", "TM-T88V"), ("ty", "EPSON TM-T88V")]);

        assert_eq!(printer.vendor.as_deref(), Some("EPSON"));
        assert_eq!(printer.model.as_deref(), Some("TM-T88V"));
        assert_eq!(printer.hostname.as_deref(), Some("EPSON1A2B3C.local"));
        assert_eq!((printer.id.as_str(), printer.name.as_str()), ("network:192.168.1.50:9100", "Caja"));
    }

    /// The spec ignores the case of a key, and so does the reading.
    #[test]
    fn the_keys_are_read_whatever_their_case() {
        let printer = announced(&[("USB_MFG", "Citizen"), ("Usb_Mdl", "CT-S310II")]);
        assert_eq!(printer.vendor.as_deref(), Some("Citizen"));
        assert_eq!(printer.model.as_deref(), Some("CT-S310II"));
    }

    /// Without the 1284 model, the human-readable make and model (`ty`) stands for it, and then the
    /// PostScript product string (`product`) without its parentheses. Neither names the maker on
    /// its own, so the vendor stays unknown.
    #[test]
    fn without_the_device_id_the_model_comes_from_ty_or_product() {
        let from_ty = announced(&[("ty", "Star TSP143IIIW"), ("product", "(TSP143)")]);
        assert_eq!(from_ty.model.as_deref(), Some("Star TSP143IIIW"));
        assert_eq!(from_ty.vendor, None);

        let from_product = announced(&[("product", "(TSP143)")]);
        assert_eq!(from_product.model.as_deref(), Some("TSP143"));
    }

    /// A printer that announces nothing, or empty values (the spec's defaults), claims no maker or
    /// model, and the page gets no such fields at all.
    #[test]
    fn a_printer_that_announces_nothing_claims_no_maker_or_model() {
        for printer in [announced(&[]), announced(&[("usb_MFG", ""), ("ty", ""), ("product", "()")])] {
            assert_eq!((printer.vendor.as_deref(), printer.model.as_deref()), (None, None));
            let json = serde_json::to_value(&printer).unwrap();
            assert!(json.get("vendor").is_none() && json.get("model").is_none(), "{json}");
        }
    }

    #[test]
    fn raw_printing_classifies_nothing() {
        // `_pdl-datastream._tcp` means "I take bytes on 9100": a thermal printer and an A4 laser
        // both say it. Calling it thermal would be guessing.
        assert_eq!(
            category_for_service("_pdl-datastream._tcp.local."),
            PRINTER_CATEGORY_UNKNOWN
        );
    }
}
