//! Xprinter's Ethernet printers, as the maker's Android SDK speaks to them (`PosUdpNet` in
//! `printer-lib`): `XP0001FIND` to UDP 9000 by the limited broadcast, answered with `XP0001FOUND`
//! and the printer's settings in the layout the Zywell modules use; `XP0001SAVE` hands it new ones.
//! Out of the box an Xprinter is at the fixed address 192.168.123.100, without DHCP.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::ops::Range;

use super::settings_protocol::SettingsProtocol;
use crate::ESCPOS_NETWORK_PORT;

/// The UDP port the printers listen on for the question and the save.
pub const DISCOVERY_PORT: u16 = 9000;

/// Where the SDK sends both the question and the save: the limited broadcast, which a printer at
/// its factory address on another network still hears.
pub(crate) const NETWORK_TARGET: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT));

const SAVE: &[u8] = b"XP0001SAVE";
/// What the SDK writes between the MAC and the address of a save.
const SAVE_MARK: [u8; 2] = [0x22, 0x00];
const MAC: Range<usize> = 0..6;
/// Address, mask and gateway, four bytes each.
const ADDRESSES: Range<usize> = 8..20;

/// The settings the SDK reads after the header: MAC, two bytes, address, mask, gateway, port and
/// DHCP.
pub(crate) static PROTOCOL: SettingsProtocol = SettingsProtocol {
    find: b"XP0001FIND",
    found: b"XP0001FOUND",
    settings_len: 23,
    save_in_automatic,
};

/// The printer's own address, mask and gateway with DHCP on, on the port the SDK saves by default.
fn save_in_automatic(settings: &[u8]) -> Vec<u8> {
    let port = ESCPOS_NETWORK_PORT.to_le_bytes();
    [SAVE, &settings[MAC], &SAVE_MARK, &settings[ADDRESSES], &port, &[1]].concat()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::discovery::setup::{Patience, PrinterToSetUp};
    use crate::discovery::AnnouncedPrinter;
    use crate::test_support::{
        bytes, module_answering, module_with_settings, AfterSave, IGGUAL_REPLY, XPRINTER_FACTORY_REPLY,
        XPRINTER_HEADERS, XPRINTER_MAC,
    };

    /// The save the maker's SDK writes (`PosUdpNet.udpNetConfig`) for that printer with DHCP on:
    /// `XP0001SAVE`, its MAC, `22 00`, its address, mask and gateway, port 9100 and DHCP on.
    const SAVE_TO_AUTOMATIC: &str = "58503030303153415645dc0d3011223322\
                                     00c0a87b64ffffff00c0a87b018c2301";

    const QUICK: Patience =
        Patience { answer: Duration::from_millis(100), comeback: Duration::from_secs(3) };

    #[test]
    fn the_printers_are_asked_on_udp_9000_by_the_limited_broadcast() {
        assert_eq!(NETWORK_TARGET.to_string(), "255.255.255.255:9000");
    }

    #[test]
    fn an_answer_carries_the_mac_and_the_dhcp_flag_where_the_sdk_reads_them() {
        let at_factory = bytes(XPRINTER_FACTORY_REPLY);
        let mut automatic = at_factory.clone();
        automatic[33] = 1;

        assert_eq!(PROTOCOL.mac_in_reply(&at_factory).as_deref(), Some(XPRINTER_MAC));
        assert_eq!(PROTOCOL.takes_address_from_router(&at_factory), Some(false));
        assert_eq!(PROTOCOL.takes_address_from_router(&automatic), Some(true));
    }

    #[test]
    fn an_answer_without_its_dhcp_flag_or_of_another_maker_is_not_read() {
        let cut_short = &bytes(XPRINTER_FACTORY_REPLY)[..33];

        assert_eq!(PROTOCOL.takes_address_from_router(cut_short), None, "an answer cut short");
        assert_eq!(PROTOCOL.mac_in_reply(&IGGUAL_REPLY), None, "a Zywell module's answer");
        assert_eq!(PROTOCOL.mac_in_reply(b"XP0001FIND"), None, "the question itself");
    }

    #[test]
    fn switching_to_automatic_saves_the_printer_own_settings_as_the_sdk_writes_them() {
        assert_eq!(
            PROTOCOL.save_switching_to_automatic(&bytes(XPRINTER_FACTORY_REPLY)),
            Some(bytes(SAVE_TO_AUTOMATIC))
        );
    }

    #[tokio::test]
    async fn an_xprinter_at_its_factory_address_is_found_to_set_up() {
        let module = module_answering(XPRINTER_HEADERS, bytes(XPRINTER_FACTORY_REPLY)).await;

        let found = PROTOCOL.find_to_set_up(module, QUICK.answer).await.unwrap();

        let at_factory =
            PrinterToSetUp { mac: XPRINTER_MAC.into(), ip: "127.0.0.1".into(), automatic: false };
        assert_eq!(found, [at_factory]);
    }

    #[tokio::test]
    async fn an_xprinter_switched_to_automatic_is_awaited_until_it_comes_back() {
        let mut back = bytes(XPRINTER_FACTORY_REPLY);
        back[33] = 1;
        let after_save = AfterSave {
            restart: Duration::from_millis(300),
            answer: Some(back),
            loses_first_question: false,
        };
        let module =
            module_with_settings(XPRINTER_HEADERS, bytes(XPRINTER_FACTORY_REPLY), after_save).await;

        let printer =
            PROTOCOL.switch_to_automatic_at(module.address, XPRINTER_MAC, QUICK).await.unwrap();

        assert_eq!(printer, AnnouncedPrinter { mac: XPRINTER_MAC.into(), ip: "127.0.0.1".into() });
        assert_eq!(module.saves(), [bytes(SAVE_TO_AUTOMATIC)]);
    }
}
