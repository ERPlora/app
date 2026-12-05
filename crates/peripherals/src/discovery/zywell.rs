//! The discovery protocol of the Zywell network modules, the Ethernet board inside Iggual and many
//! other 58/80 mm thermal printers, as their maker's network tool uses it: `ZY0001FIND` to UDP
//! 1460, broadcast to the network, and every printer answers `ZY0001FOUND` with its MAC. It works
//! where the system keeps its neighbour table to itself, as Android does.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::net::UdpSocket;

use super::AnnouncedPrinter;

/// The UDP port the modules listen on for the question.
pub const DISCOVERY_PORT: u16 = 1460;

const FIND: &[u8] = b"ZY0001FIND";
const FOUND: &[u8] = b"ZY0001FOUND";
const MAC_LEN: usize = 6;

/// The MAC in a `ZY0001FOUND` answer: the six bytes right after the header. Anything else is not
/// an answer.
pub(crate) fn mac_in_reply(reply: &[u8]) -> Option<String> {
    let mac = reply.strip_prefix(FOUND)?.get(..MAC_LEN)?;
    Some(mac.iter().map(|octet| format!("{octet:02X}")).collect::<Vec<_>>().join(":"))
}

/// The broadcast address of each /24 network the device is on, on the discovery port.
pub(crate) fn broadcast_targets(prefixes: &[String]) -> Vec<SocketAddr> {
    prefixes
        .iter()
        .filter_map(|prefix| format!("{prefix}.255:{DISCOVERY_PORT}").parse().ok())
        .collect()
}

/// Asks every target and gathers the answers that arrive within `window`, one per printer. The
/// printer's address is the one its answer comes from.
///
/// Never fails: a network it cannot use is logged and leaves the list shorter.
pub(crate) async fn find(targets: &[SocketAddr], window: Duration) -> Vec<AnnouncedPrinter> {
    let socket = match UdpSocket::bind("0.0.0.0:0").await {
        Ok(socket) => socket,
        Err(e) => {
            tracing::warn!("cannot open a socket to ask the printers for their MAC: {e}");
            return Vec::new();
        }
    };
    if let Err(e) = socket.set_broadcast(true) {
        tracing::warn!("cannot broadcast to ask the printers for their MAC: {e}");
        return Vec::new();
    }
    for target in targets {
        if let Err(e) = socket.send_to(FIND, target).await {
            tracing::warn!("cannot ask the printers on {target} for their MAC: {e}");
        }
    }

    gather(&socket, window).await
}

/// The answers that reach `socket` within `window`, one per MAC.
async fn gather(socket: &UdpSocket, window: Duration) -> Vec<AnnouncedPrinter> {
    let deadline = tokio::time::Instant::now() + window;
    let mut found: Vec<AnnouncedPrinter> = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        let received = tokio::time::timeout_at(deadline, socket.recv_from(&mut buf)).await;
        let (len, from) = match received {
            Err(_) => break,
            Ok(Err(e)) => {
                // Windows reports an earlier datagram nobody took as an error on the next read.
                tracing::debug!("an answer to the printer search could not be read: {e}");
                continue;
            }
            Ok(Ok(datagram)) => datagram,
        };
        let Some(mac) = mac_in_reply(&buf[..len]) else { continue };
        if !found.iter().any(|printer| printer.mac == mac) {
            found.push(AnnouncedPrinter { mac, ip: from.ip().to_string() });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer of an Iggual 80 mm printer (module `ZY80-Q1`), captured on a shop network: MAC
    /// `00:52:2C:AA:32:C5` (the one ARP gives for it), then its address 192.168.100.174, mask,
    /// gateway, port 9100 and model.
    const IGGUAL_REPLY: [u8; 64] = [
        0x5a, 0x59, 0x30, 0x30, 0x30, 0x31, 0x46, 0x4f, 0x55, 0x4e, 0x44, 0x00, 0x52, 0x2c, 0xaa,
        0x32, 0xc5, 0x3c, 0x00, 0xc0, 0xa8, 0x64, 0xae, 0xff, 0xff, 0xff, 0x00, 0xc0, 0xa8, 0x64,
        0x01, 0x8c, 0x23, 0x01, 0x5a, 0x59, 0x38, 0x30, 0x2d, 0x51, 0x31, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x01, 0x13, 0x00,
    ];

    #[test]
    fn a_printer_answer_carries_its_mac() {
        assert_eq!(mac_in_reply(&IGGUAL_REPLY).as_deref(), Some("00:52:2C:AA:32:C5"));
    }

    #[test]
    fn a_datagram_that_is_not_an_answer_carries_no_mac() {
        assert_eq!(mac_in_reply(b"ZY0001FIND"), None, "the question itself");
        assert_eq!(mac_in_reply(b"ZY0001FOUND\x00\x52"), None, "an answer cut short");
        assert_eq!(mac_in_reply(&IGGUAL_REPLY[1..]), None, "another protocol");
    }

    #[test]
    fn the_question_goes_to_the_broadcast_address_of_each_network() {
        let prefixes = vec!["192.168.100".to_string(), "10.0.0".to_string()];
        let targets: Vec<String> =
            broadcast_targets(&prefixes).iter().map(ToString::to_string).collect();
        assert_eq!(targets, ["192.168.100.255:1460", "10.0.0.255:1460"]);
    }

    async fn module_answering(reply: &[u8]) -> SocketAddr {
        crate::test_support::zywell_module_answering(reply.to_vec()).await
    }

    #[tokio::test]
    async fn the_printers_that_answer_are_found_with_their_mac_and_address() {
        let module = module_answering(&IGGUAL_REPLY).await;

        let found = find(&[module], Duration::from_millis(500)).await;

        assert_eq!(
            found,
            [AnnouncedPrinter { mac: "00:52:2C:AA:32:C5".into(), ip: "127.0.0.1".into() }]
        );
    }

    #[tokio::test]
    async fn a_printer_asked_twice_is_found_once() {
        let module = module_answering(&IGGUAL_REPLY).await;

        let found = find(&[module, module], Duration::from_millis(500)).await;

        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[tokio::test]
    async fn with_nobody_answering_the_search_ends_with_its_window() {
        let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let started = std::time::Instant::now();

        let found = find(&[silent.local_addr().unwrap()], Duration::from_millis(200)).await;

        assert!(found.is_empty());
        assert!(started.elapsed() < Duration::from_secs(2), "took {:?}", started.elapsed());
    }
}
