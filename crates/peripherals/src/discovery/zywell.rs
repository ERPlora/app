//! The discovery protocol of the Zywell network modules, the Ethernet board inside Iggual and many
//! other 58/80 mm thermal printers, as their maker's network tool uses it: `ZY0001FIND` to UDP
//! 1460, broadcast to the network, and every printer answers `ZY0001FOUND` with its MAC. It works
//! where the system keeps its neighbour table to itself, as Android does.
//!
//! The same protocol changes a module's network settings: it takes back the settings of its answer
//! as a `ZY0001SAVE`, saves them and restarts. That is how a printer straight out of the box, still
//! at its factory address on another network, is switched to take its address from the router
//! ([`super::setup`]).

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

use super::settings_protocol::{SettingsProtocol, DHCP_AT};

/// The UDP port the modules listen on for the question.
pub const DISCOVERY_PORT: u16 = 1460;

/// Where a printer that may still be at its factory address is asked: the limited broadcast. On
/// another network a module ignores the broadcast address of the device's network and answers only
/// this one.
pub const SETUP_TARGET: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT));

const SAVE: &[u8] = b"ZY0001SAVE";
/// A `ZY0001SAVE` is as long as an answer.
const DATAGRAM_LEN: usize = 64;

/// The module's settings follow its answer's header: MAC, address, mask, gateway, port, DHCP and
/// model. The three bytes after them change from one answer to the next: they are not settings,
/// and they are never sent back.
pub(crate) static PROTOCOL: SettingsProtocol = SettingsProtocol {
    find: b"ZY0001FIND",
    found: b"ZY0001FOUND",
    settings_len: 50,
    save_in_automatic,
};

/// The module's own settings with DHCP on, so nothing else changes.
fn save_in_automatic(settings: &[u8]) -> Vec<u8> {
    let mut save = [SAVE, settings].concat();
    save[SAVE.len() + DHCP_AT] = 1;
    save.resize(DATAGRAM_LEN, 0);
    save
}

/// The broadcast address of each /24 network the device is on, on the discovery port.
pub(crate) fn broadcast_targets(prefixes: &[String]) -> Vec<SocketAddr> {
    prefixes
        .iter()
        .filter_map(|prefix| format!("{prefix}.255:{DISCOVERY_PORT}").parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::discovery::setup::Patience;
    use crate::discovery::AnnouncedPrinter;
    use crate::test_support::{
        bytes, zywell_module_with_settings, AfterSave, FACTORY_REPLY, IGGUAL_MAC, IGGUAL_REPLY,
    };

    /// The `ZY0001SAVE` that switched that printer from its factory address to the router's: its
    /// own settings with DHCP on. Sent from 192.168.100.154, it came back about 8 s later at
    /// 192.168.100.174.
    const SAVE_TO_AUTOMATIC: &str = "5a59303030315341564500522caa32c53c00c0a80164ffff\
                                     ff00c0a801018c23015a5938302d51310000000000000000\
                                     00000000000000000000011300000000";

    #[test]
    fn switching_to_automatic_sends_back_the_printer_own_settings_with_dhcp_on() {
        assert_eq!(
            PROTOCOL.save_switching_to_automatic(&bytes(FACTORY_REPLY)),
            Some(bytes(SAVE_TO_AUTOMATIC))
        );
    }

    #[test]
    fn the_leftovers_at_the_end_of_an_answer_are_not_sent_back() {
        // The last three bytes change from one answer to the next: they are not settings.
        let mut reply = bytes(FACTORY_REPLY);
        reply[61..].copy_from_slice(&[0x8d, 0xd6, 0x60]);

        assert_eq!(PROTOCOL.save_switching_to_automatic(&reply), Some(bytes(SAVE_TO_AUTOMATIC)));
    }

    #[test]
    fn a_printer_to_set_up_is_asked_by_the_limited_broadcast() {
        // At its factory address a printer ignores the broadcast address of the device's network
        // and answers only this one.
        assert_eq!(SETUP_TARGET.to_string(), "255.255.255.255:1460");
    }

    #[test]
    fn the_question_goes_to_the_broadcast_address_of_each_network() {
        let prefixes = vec!["192.168.100".to_string(), "10.0.0".to_string()];
        let targets: Vec<String> =
            broadcast_targets(&prefixes).iter().map(ToString::to_string).collect();
        assert_eq!(targets, ["192.168.100.255:1460", "10.0.0.255:1460"]);
    }

    #[tokio::test]
    async fn an_iggual_switched_to_automatic_is_sent_its_own_settings_with_dhcp_on() {
        let after_save = AfterSave {
            restart: Duration::from_millis(300),
            answer: Some(IGGUAL_REPLY.to_vec()),
            loses_first_question: false,
        };
        let module = zywell_module_with_settings(bytes(FACTORY_REPLY), after_save).await;
        let quick = Patience { answer: Duration::from_millis(100), comeback: Duration::from_secs(3) };

        let printer = PROTOCOL.switch_to_automatic_at(module.address, IGGUAL_MAC, quick).await.unwrap();

        assert_eq!(printer, AnnouncedPrinter { mac: IGGUAL_MAC.into(), ip: "127.0.0.1".into() });
        assert_eq!(module.saves(), [bytes(SAVE_TO_AUTOMATIC)]);
    }
}
