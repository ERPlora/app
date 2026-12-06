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
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::time::Instant;

use super::setup::PrinterToSetUp;
use super::{AnnouncedPrinter, ANNOUNCE_WINDOW};
use crate::registry::mac::normalize_mac;
use crate::{PeripheralError, Result};

/// The UDP port the modules listen on for the question.
pub const DISCOVERY_PORT: u16 = 1460;

/// Where a printer that may still be at its factory address is asked: the limited broadcast. On
/// another network a module ignores the broadcast address of the device's network and answers only
/// this one.
pub const SETUP_TARGET: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT));

const FIND: &[u8] = b"ZY0001FIND";
const FOUND: &[u8] = b"ZY0001FOUND";
const SAVE: &[u8] = b"ZY0001SAVE";
const MAC_LEN: usize = 6;
/// The module's settings, right after the header of its answer: MAC, address, mask, gateway, port,
/// DHCP and model. The three bytes after them change from one answer to the next: they are not
/// settings, and they are never sent back.
const SETTINGS_LEN: usize = 50;
/// Where, in the settings, the module says whether it takes its address from the router.
const DHCP_AT: usize = 22;
/// A `ZY0001SAVE` is as long as an answer.
const DATAGRAM_LEN: usize = 64;

/// How long a printer gets to answer a question, and to come back after restarting with new
/// settings: an Iggual comes back with the router's address in about 8 s.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Patience {
    pub(crate) answer: Duration,
    pub(crate) comeback: Duration,
}

pub(crate) const PATIENCE: Patience =
    Patience { answer: ANNOUNCE_WINDOW, comeback: Duration::from_secs(30) };

/// Questions a printer has to leave unanswered before it counts as restarting: one lost datagram is
/// not a restart.
const QUIET_WHILE_RESTARTING: u32 = 2;

/// The MAC in a `ZY0001FOUND` answer: the six bytes right after the header. Anything else is not
/// an answer.
pub(crate) fn mac_in_reply(reply: &[u8]) -> Option<String> {
    let mac = reply.strip_prefix(FOUND)?.get(..MAC_LEN)?;
    Some(mac.iter().map(|octet| format!("{octet:02X}")).collect::<Vec<_>>().join(":"))
}

fn settings_in_reply(reply: &[u8]) -> Option<&[u8]> {
    reply.strip_prefix(FOUND)?.get(..SETTINGS_LEN)
}

/// Whether the module that sent `reply` takes its address from the router (DHCP). `None` if it is
/// not an answer.
pub(crate) fn takes_address_from_router(reply: &[u8]) -> Option<bool> {
    Some(settings_in_reply(reply)?[DHCP_AT] == 1)
}

/// The `ZY0001SAVE` that switches the module that sent `reply` to take its address from the
/// router: its own settings with DHCP on, so nothing else changes.
pub(crate) fn save_switching_to_automatic(reply: &[u8]) -> Option<Vec<u8>> {
    let mut save = [SAVE, settings_in_reply(reply)?].concat();
    save[SAVE.len() + DHCP_AT] = 1;
    save.resize(DATAGRAM_LEN, 0);
    Some(save)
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
    let socket = match broadcast_socket().await {
        Ok(socket) => socket,
        Err(e) => {
            tracing::warn!("cannot open a socket to ask the printers for their MAC: {e}");
            return Vec::new();
        }
    };
    for target in targets {
        if let Err(e) = socket.send_to(FIND, target).await {
            tracing::warn!("cannot ask the printers on {target} for their MAC: {e}");
        }
    }

    let found = gather(&socket, window, |reply| Some((mac_in_reply(reply)?, ()))).await;
    found
        .into_iter()
        .map(|(mac, (), from)| AnnouncedPrinter { mac, ip: from.ip().to_string() })
        .collect()
}

/// Asks `target` for the printers to set up and gathers the answers that arrive within `window`,
/// one per printer, each with whether it already takes its address from the router.
///
/// A question that cannot leave the device is an error: an empty list says that no printer
/// answered.
pub(crate) async fn find_to_set_up(
    target: SocketAddr,
    window: Duration,
) -> Result<Vec<PrinterToSetUp>> {
    let socket = broadcast_socket().await?;
    socket.send_to(FIND, target).await?;
    let mode = |reply: &[u8]| Some((mac_in_reply(reply)?, takes_address_from_router(reply)?));
    let found = gather(&socket, window, mode).await;
    Ok(found
        .into_iter()
        .map(|(mac, automatic, from)| PrinterToSetUp { mac, ip: from.ip().to_string(), automatic })
        .collect())
}

/// Switches the printer with `mac` that answers at `target` to take its address from the router
/// (DHCP) and returns it as it comes back, at its new address. Asked by the limited broadcast
/// ([`SETUP_TARGET`]), a printer straight out of the box, still at its factory address on another
/// network, is reached too.
///
/// A printer that already takes its address from the router is returned as it is: saving would
/// restart it for nothing.
pub(crate) async fn switch_to_automatic_at(
    target: SocketAddr,
    mac: &str,
    patience: Patience,
) -> Result<AnnouncedPrinter> {
    let mac = normalize_mac(mac);
    let mac = mac.as_str();
    let socket = broadcast_socket().await?;
    let its_answer = |reply: &[u8]| {
        let save = save_switching_to_automatic(reply)?;
        (mac_in_reply(reply)? == mac).then(|| (is_automatic(reply), save))
    };
    let Some(((automatic, save), from)) = ask(&socket, target, patience.answer, its_answer).await?
    else {
        return Err(PeripheralError::Unreachable(format!("no printer with MAC {mac} answered")));
    };
    if automatic {
        return Ok(AnnouncedPrinter { mac: mac.to_owned(), ip: from.ip().to_string() });
    }
    socket.send_to(&save, target).await?;
    await_comeback(&socket, target, mac, patience).await
}

/// Asks for the printer with `mac` until it answers in automatic after restarting. Right after
/// the save it still answers for about 1.5 s, already in automatic but at its old address; then it
/// goes quiet for about 5 s while it restarts. Only an answer after that silence counts.
async fn await_comeback(
    socket: &UdpSocket,
    target: SocketAddr,
    mac: &str,
    patience: Patience,
) -> Result<AnnouncedPrinter> {
    let deadline = Instant::now() + patience.comeback;
    let automatic = |reply: &[u8]| (mac_in_reply(reply)? == mac).then(|| is_automatic(reply));
    let mut unanswered = 0;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let window = left.min(patience.answer);
        let asked_at = Instant::now();
        match ask(socket, target, window, automatic).await? {
            None => unanswered += 1,
            Some((true, from)) if unanswered >= QUIET_WHILE_RESTARTING => {
                return Ok(AnnouncedPrinter { mac: mac.to_owned(), ip: from.ip().to_string() });
            }
            Some(_) => tokio::time::sleep_until(asked_at + window).await,
        }
    }
    Err(PeripheralError::Unreachable(format!(
        "the printer {mac} restarted and did not come back with an address from the router"
    )))
}

fn is_automatic(reply: &[u8]) -> bool {
    takes_address_from_router(reply) == Some(true)
}

async fn broadcast_socket() -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    socket.set_broadcast(true)?;
    Ok(socket)
}

/// Asks `target` and waits up to `window` for the first answer `read` takes.
async fn ask<T>(
    socket: &UdpSocket,
    target: SocketAddr,
    window: Duration,
    read: impl Fn(&[u8]) -> Option<T>,
) -> Result<Option<(T, SocketAddr)>> {
    socket.send_to(FIND, target).await?;
    Ok(next_answer(socket, Instant::now() + window, read).await)
}

/// The answers `read` takes among those reaching `socket` within `window`, one per printer, with
/// where each came from: `read` gives the printer's MAC and what else is wanted from its answer.
async fn gather<T>(
    socket: &UdpSocket,
    window: Duration,
    read: impl Fn(&[u8]) -> Option<(String, T)>,
) -> Vec<(String, T, SocketAddr)> {
    let deadline = Instant::now() + window;
    let mut found: Vec<(String, T, SocketAddr)> = Vec::new();
    while let Some(((mac, rest), from)) = next_answer(socket, deadline, &read).await {
        if !found.iter().any(|(known, ..)| *known == mac) {
            found.push((mac, rest, from));
        }
    }
    found
}

/// What `read` makes of the first datagram it takes among those reaching `socket` before
/// `deadline`, with where that datagram came from.
async fn next_answer<T>(
    socket: &UdpSocket,
    deadline: Instant,
    read: impl Fn(&[u8]) -> Option<T>,
) -> Option<(T, SocketAddr)> {
    let mut buf = [0u8; 512];
    loop {
        match tokio::time::timeout_at(deadline, socket.recv_from(&mut buf)).await {
            Err(_) => return None,
            Ok(Err(e)) => {
                // Windows reports an earlier datagram nobody took as an error on the next read.
                tracing::debug!("an answer from the printers could not be read: {e}");
            }
            Ok(Ok((len, from))) => {
                if let Some(answer) = read(&buf[..len]) {
                    return Some((answer, from));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn a_printer_answer_says_whether_it_takes_its_address_from_the_router() {
        assert_eq!(takes_address_from_router(&IGGUAL_REPLY), Some(true));
        assert_eq!(takes_address_from_router(&bytes(FACTORY_REPLY)), Some(false));
        assert_eq!(takes_address_from_router(b"ZY0001FIND"), None, "the question itself");
        assert_eq!(takes_address_from_router(&IGGUAL_REPLY[..40]), None, "an answer cut short");
    }

    #[test]
    fn switching_to_automatic_sends_back_the_printer_own_settings_with_dhcp_on() {
        assert_eq!(
            save_switching_to_automatic(&bytes(FACTORY_REPLY)),
            Some(bytes(SAVE_TO_AUTOMATIC))
        );
    }

    #[test]
    fn the_leftovers_at_the_end_of_an_answer_are_not_sent_back() {
        // The last three bytes change from one answer to the next: they are not settings.
        let mut reply = bytes(FACTORY_REPLY);
        reply[61..].copy_from_slice(&[0x8d, 0xd6, 0x60]);

        assert_eq!(save_switching_to_automatic(&reply), Some(bytes(SAVE_TO_AUTOMATIC)));
    }

    #[test]
    fn a_datagram_that_is_not_an_answer_gives_nothing_to_send_back() {
        assert_eq!(save_switching_to_automatic(b"ZY0001FIND"), None, "the question itself");
        assert_eq!(save_switching_to_automatic(&IGGUAL_REPLY[..40]), None, "an answer cut short");
    }

    #[test]
    fn a_printer_to_set_up_is_asked_by_the_limited_broadcast() {
        // At its factory address a printer ignores the broadcast address of the device's network
        // and answers only this one.
        assert_eq!(SETUP_TARGET.to_string(), "255.255.255.255:1460");
    }

    const RESTART: Duration = Duration::from_millis(600);
    const QUICK: Patience =
        Patience { answer: Duration::from_millis(100), comeback: Duration::from_secs(3) };

    fn restarting_into(answer: Option<Vec<u8>>) -> AfterSave {
        AfterSave { restart: RESTART, answer, loses_first_question: false }
    }

    #[tokio::test]
    async fn a_printer_switched_to_automatic_is_awaited_until_it_comes_back() {
        let module = zywell_module_with_settings(
            bytes(FACTORY_REPLY),
            restarting_into(Some(IGGUAL_REPLY.to_vec())),
        )
        .await;
        let started = std::time::Instant::now();

        let printer = switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK).await.unwrap();

        assert_eq!(printer, AnnouncedPrinter { mac: IGGUAL_MAC.into(), ip: "127.0.0.1".into() });
        assert_eq!(module.saves(), [bytes(SAVE_TO_AUTOMATIC)]);
        // Right after the save it still answers, in automatic but at its old address: only an
        // answer after its restart says where it is now.
        let restarted = crate::test_support::MODULE_ANSWERS_BEFORE_RESTART + RESTART;
        assert!(started.elapsed() >= restarted, "taken back before its restart");
        // One question per window: the network is not flooded while the printer restarts.
        assert!(module.questions() <= 15, "asked {} times", module.questions());
    }

    #[tokio::test]
    async fn one_question_lost_right_after_the_save_is_not_taken_for_the_restart() {
        let after_save = AfterSave { loses_first_question: true, ..restarting_into(None) };
        let module = zywell_module_with_settings(bytes(FACTORY_REPLY), after_save).await;

        let outcome = switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK).await;

        // It never comes back: the only answers in automatic were the ones before its restart.
        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
    }

    #[tokio::test]
    async fn a_printer_that_restarts_but_comes_back_at_its_fixed_address_is_an_error() {
        // A module whose firmware takes the save but not its DHCP byte.
        let still_fixed = restarting_into(Some(bytes(FACTORY_REPLY)));
        let module = zywell_module_with_settings(bytes(FACTORY_REPLY), still_fixed).await;

        let outcome = switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK).await;

        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
    }

    #[tokio::test]
    async fn a_printer_that_does_not_come_back_from_its_restart_is_an_error() {
        let module =
            zywell_module_with_settings(bytes(FACTORY_REPLY), restarting_into(None))
                .await;

        let outcome = switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK).await;

        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
        assert_eq!(module.saves().len(), 1);
    }

    #[tokio::test]
    async fn a_printer_that_misses_the_save_and_stays_at_its_fixed_address_is_an_error() {
        // A datagram can be lost: the printer goes on answering with its old settings.
        let module = module_answering(&bytes(FACTORY_REPLY)).await;

        let outcome = switch_to_automatic_at(module, IGGUAL_MAC, QUICK).await;

        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
    }

    #[tokio::test]
    async fn another_printer_in_automatic_is_not_taken_for_the_one_switched() {
        let mut other = IGGUAL_REPLY;
        other[11..17].copy_from_slice(&[0x00, 0x52, 0x2c, 0x01, 0x02, 0x03]);
        let module = zywell_module_with_settings(
            bytes(FACTORY_REPLY),
            restarting_into(Some(other.to_vec())),
        )
        .await;

        let outcome = switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK).await;

        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
    }

    #[tokio::test]
    async fn a_printer_already_in_automatic_is_not_restarted() {
        let module = zywell_module_with_settings(
            IGGUAL_REPLY.to_vec(),
            restarting_into(None),
        )
        .await;

        let printer = switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK).await.unwrap();

        assert_eq!(printer.ip, "127.0.0.1");
        assert!(module.saves().is_empty(), "a save restarts the printer");
    }

    #[tokio::test]
    async fn only_the_printer_asked_for_is_switched() {
        let module = zywell_module_with_settings(
            bytes(FACTORY_REPLY),
            restarting_into(Some(IGGUAL_REPLY.to_vec())),
        )
        .await;

        let outcome = switch_to_automatic_at(module.address, "00:11:22:33:44:55", QUICK).await;

        assert!(matches!(outcome, Err(PeripheralError::Unreachable(_))), "{outcome:?}");
        assert!(module.saves().is_empty(), "another printer was restarted");
    }

    #[tokio::test]
    async fn a_mac_written_in_lower_case_or_with_dashes_is_the_same_printer() {
        let module = zywell_module_with_settings(
            bytes(FACTORY_REPLY),
            restarting_into(Some(IGGUAL_REPLY.to_vec())),
        )
        .await;

        let printer =
            switch_to_automatic_at(module.address, "00-52-2c-aa-32-c5", QUICK).await.unwrap();

        assert_eq!(printer.mac, IGGUAL_MAC);
        assert_eq!(module.saves(), [bytes(SAVE_TO_AUTOMATIC)]);
    }

    #[tokio::test]
    async fn a_printer_at_its_factory_address_is_found_to_set_up() {
        let module = module_answering(&bytes(FACTORY_REPLY)).await;

        let found = find_to_set_up(module, QUICK.answer).await.unwrap();

        let at_factory =
            PrinterToSetUp { mac: IGGUAL_MAC.into(), ip: "127.0.0.1".into(), automatic: false };
        assert_eq!(found, [at_factory]);
    }

    #[tokio::test]
    async fn a_printer_already_in_automatic_is_found_as_such() {
        let module = module_answering(&IGGUAL_REPLY).await;

        let found = find_to_set_up(module, QUICK.answer).await.unwrap();

        assert!(found.iter().all(|printer| printer.automatic), "{found:?}");
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[tokio::test]
    async fn an_answer_without_its_settings_is_not_a_printer_to_set_up() {
        let module = module_answering(&IGGUAL_REPLY[..40]).await;

        let found = find_to_set_up(module, QUICK.answer).await.unwrap();

        assert!(found.is_empty(), "{found:?}");
    }

    #[tokio::test]
    async fn a_question_that_cannot_leave_the_device_is_an_error_not_an_empty_list() {
        // An IPv6 address from an IPv4 socket: the system refuses to send it.
        let nowhere: SocketAddr = "[::1]:1460".parse().unwrap();

        let outcome = find_to_set_up(nowhere, QUICK.answer).await;

        assert!(matches!(outcome, Err(PeripheralError::Io(_))), "{outcome:?}");
    }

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
