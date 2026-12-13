//! The UDP protocol the Ethernet boards of many 58/80 mm thermal printers speak, each maker with its
//! own headers: a `FIND`, broadcast, is answered by every printer with a `FOUND` and its network
//! settings, and a `SAVE` hands it new ones. The settings follow the header in the same layout:
//! MAC, two bytes, address, mask, gateway, port (little-endian) and the DHCP flag.
//!
//! The same exchange switches a printer straight out of the box, still at its factory address on
//! another network, to take its address from the router ([`super::setup`]).

use std::net::SocketAddr;
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::time::Instant;

use super::setup::{Patience, PrinterToSetUp};
use super::udp::{ask_for_macs, broadcast_socket, gather, next_answer};
use super::{AnnouncedPrinter, ANNOUNCE_WINDOW};
use crate::registry::mac::normalize_mac;
use crate::{PeripheralError, Result};

const MAC_LEN: usize = 6;
/// Where, in the settings, the printer says whether it takes its address from the router.
pub(crate) const DHCP_AT: usize = 22;

/// An Iggual comes back with the router's address in about 8 s; Xprinter's own tool waits 10 s
/// for its printer after a save.
pub(crate) const PATIENCE: Patience = Patience {
    answer: ANNOUNCE_WINDOW,
    comeback: Duration::from_secs(30),
};

/// Questions a printer has to leave unanswered before it counts as restarting: one lost datagram is
/// not a restart.
const QUIET_WHILE_RESTARTING: u32 = 2;

/// One maker's headers and save on the shared layout.
pub(crate) struct SettingsProtocol {
    pub(crate) find: &'static [u8],
    pub(crate) found: &'static [u8],
    /// How many bytes of settings an answer carries, from the MAC on.
    pub(crate) settings_len: usize,
    /// The datagram that saves `settings` (as the printer answered them) with DHCP on.
    pub(crate) save_in_automatic: fn(&[u8]) -> Vec<u8>,
}

impl SettingsProtocol {
    /// The MAC in an answer: the six bytes right after the header. Anything else is not an answer.
    pub(crate) fn mac_in_reply(&self, reply: &[u8]) -> Option<String> {
        let mac = reply.strip_prefix(self.found)?.get(..MAC_LEN)?;
        Some(
            mac.iter()
                .map(|octet| format!("{octet:02X}"))
                .collect::<Vec<_>>()
                .join(":"),
        )
    }

    fn settings_in_reply<'a>(&self, reply: &'a [u8]) -> Option<&'a [u8]> {
        reply.strip_prefix(self.found)?.get(..self.settings_len)
    }

    /// Whether the printer that sent `reply` takes its address from the router (DHCP). `None` if
    /// it is not an answer.
    pub(crate) fn takes_address_from_router(&self, reply: &[u8]) -> Option<bool> {
        Some(*self.settings_in_reply(reply)?.get(DHCP_AT)? == 1)
    }

    /// The save that switches the printer that sent `reply` to take its address from the router.
    pub(crate) fn save_switching_to_automatic(&self, reply: &[u8]) -> Option<Vec<u8>> {
        Some((self.save_in_automatic)(self.settings_in_reply(reply)?))
    }

    fn is_automatic(&self, reply: &[u8]) -> bool {
        self.takes_address_from_router(reply) == Some(true)
    }

    /// Asks every target and gathers the answers that arrive within `window`, one per printer. The
    /// printer's address is the one its answer comes from.
    ///
    /// Never fails: a network it cannot use is logged and leaves the list shorter.
    pub(crate) async fn find(
        &self,
        targets: &[SocketAddr],
        window: Duration,
    ) -> Vec<AnnouncedPrinter> {
        ask_for_macs(targets, self.find, window, |reply| self.mac_in_reply(reply)).await
    }

    /// Asks `target` for the printers to set up and gathers the answers that arrive within
    /// `window`, one per printer, each with whether it already takes its address from the router.
    ///
    /// A question that cannot leave the device is an error: an empty list says that no printer
    /// answered.
    pub(crate) async fn find_to_set_up(
        &self,
        target: SocketAddr,
        window: Duration,
    ) -> Result<Vec<PrinterToSetUp>> {
        let socket = broadcast_socket().await?;
        socket.send_to(self.find, target).await?;
        let mode = |reply: &[u8]| {
            Some((
                self.mac_in_reply(reply)?,
                self.takes_address_from_router(reply)?,
            ))
        };
        let found = gather(&socket, window, mode).await;
        Ok(found
            .into_iter()
            .map(|(mac, automatic, from)| PrinterToSetUp {
                mac,
                ip: from.ip().to_string(),
                automatic,
            })
            .collect())
    }

    /// Switches the printer with `mac` that answers at `target` to take its address from the
    /// router (DHCP) and returns it as it comes back, at its new address. Asked by the limited
    /// broadcast, a printer straight out of the box, still at its factory address on another
    /// network, is reached too.
    ///
    /// A printer that already takes its address from the router is returned as it is: saving
    /// would restart it for nothing.
    pub(crate) async fn switch_to_automatic_at(
        &self,
        target: SocketAddr,
        mac: &str,
        patience: Patience,
    ) -> Result<AnnouncedPrinter> {
        let mac = normalize_mac(mac);
        let mac = mac.as_str();
        let socket = broadcast_socket().await?;
        let its_answer = |reply: &[u8]| {
            let save = self.save_switching_to_automatic(reply)?;
            (self.mac_in_reply(reply)? == mac).then(|| (self.is_automatic(reply), save))
        };
        let Some(((automatic, save), from)) = self
            .ask(&socket, target, patience.answer, its_answer)
            .await?
        else {
            return Err(PeripheralError::Unreachable(format!(
                "no printer with MAC {mac} answered"
            )));
        };
        if automatic {
            return Ok(AnnouncedPrinter {
                mac: mac.to_owned(),
                ip: from.ip().to_string(),
            });
        }
        socket.send_to(&save, target).await?;
        self.await_comeback(&socket, target, mac, patience).await
    }

    /// Asks for the printer with `mac` until it answers in automatic after restarting. Right after
    /// the save it still answers for a moment, already in automatic but at its old address; then
    /// it goes quiet while it restarts. Only an answer after that silence counts.
    async fn await_comeback(
        &self,
        socket: &UdpSocket,
        target: SocketAddr,
        mac: &str,
        patience: Patience,
    ) -> Result<AnnouncedPrinter> {
        let deadline = Instant::now() + patience.comeback;
        let automatic =
            |reply: &[u8]| (self.mac_in_reply(reply)? == mac).then(|| self.is_automatic(reply));
        let mut unanswered = 0;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let window = left.min(patience.answer);
            let asked_at = Instant::now();
            match self.ask(socket, target, window, automatic).await? {
                None => unanswered += 1,
                Some((true, from)) if unanswered >= QUIET_WHILE_RESTARTING => {
                    return Ok(AnnouncedPrinter {
                        mac: mac.to_owned(),
                        ip: from.ip().to_string(),
                    });
                }
                Some(_) => tokio::time::sleep_until(asked_at + window).await,
            }
        }
        Err(PeripheralError::Unreachable(format!(
            "the printer {mac} restarted and did not come back with an address from the router"
        )))
    }

    /// Asks `target` and waits up to `window` for the first answer `read` takes.
    async fn ask<T>(
        &self,
        socket: &UdpSocket,
        target: SocketAddr,
        window: Duration,
        read: impl Fn(&[u8]) -> Option<T>,
    ) -> Result<Option<(T, SocketAddr)>> {
        socket.send_to(self.find, target).await?;
        Ok(next_answer(socket, Instant::now() + window, read).await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::zywell::PROTOCOL as ZYWELL;
    use crate::test_support::{
        bytes, zywell_module_answering, zywell_module_with_settings, AfterSave, FACTORY_REPLY,
        IGGUAL_MAC, IGGUAL_REPLY,
    };

    const RESTART: Duration = Duration::from_millis(600);
    const QUICK: Patience = Patience {
        answer: Duration::from_millis(100),
        comeback: Duration::from_secs(3),
    };

    fn restarting_into(answer: Option<Vec<u8>>) -> AfterSave {
        AfterSave {
            restart: RESTART,
            answer,
            loses_first_question: false,
        }
    }

    #[test]
    fn a_printer_answer_says_whether_it_takes_its_address_from_the_router() {
        assert_eq!(ZYWELL.takes_address_from_router(&IGGUAL_REPLY), Some(true));
        assert_eq!(
            ZYWELL.takes_address_from_router(&bytes(FACTORY_REPLY)),
            Some(false)
        );
        assert_eq!(
            ZYWELL.takes_address_from_router(b"ZY0001FIND"),
            None,
            "the question itself"
        );
        let cut_short = &IGGUAL_REPLY[..40];
        assert_eq!(
            ZYWELL.takes_address_from_router(cut_short),
            None,
            "an answer cut short"
        );
    }

    #[test]
    fn a_datagram_that_is_not_an_answer_gives_nothing_to_send_back() {
        assert_eq!(
            ZYWELL.save_switching_to_automatic(b"ZY0001FIND"),
            None,
            "the question itself"
        );
        let cut_short = &IGGUAL_REPLY[..40];
        assert_eq!(
            ZYWELL.save_switching_to_automatic(cut_short),
            None,
            "an answer cut short"
        );
    }

    #[test]
    fn a_printer_answer_carries_its_mac() {
        assert_eq!(
            ZYWELL.mac_in_reply(&IGGUAL_REPLY).as_deref(),
            Some("00:52:2C:AA:32:C5")
        );
    }

    #[test]
    fn a_datagram_that_is_not_an_answer_carries_no_mac() {
        assert_eq!(
            ZYWELL.mac_in_reply(b"ZY0001FIND"),
            None,
            "the question itself"
        );
        assert_eq!(
            ZYWELL.mac_in_reply(b"ZY0001FOUND\x00\x52"),
            None,
            "an answer cut short"
        );
        assert_eq!(
            ZYWELL.mac_in_reply(&IGGUAL_REPLY[1..]),
            None,
            "another protocol"
        );
    }

    #[tokio::test]
    async fn a_printer_switched_to_automatic_is_awaited_until_it_comes_back() {
        let module = zywell_module_with_settings(
            bytes(FACTORY_REPLY),
            restarting_into(Some(IGGUAL_REPLY.to_vec())),
        )
        .await;
        let started = std::time::Instant::now();

        let printer = ZYWELL
            .switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK)
            .await
            .unwrap();

        assert_eq!(
            printer,
            AnnouncedPrinter {
                mac: IGGUAL_MAC.into(),
                ip: "127.0.0.1".into()
            }
        );
        assert_eq!(module.saves().len(), 1);
        // Right after the save it still answers, in automatic but at its old address: only an
        // answer after its restart says where it is now.
        let restarted = crate::test_support::MODULE_ANSWERS_BEFORE_RESTART + RESTART;
        assert!(
            started.elapsed() >= restarted,
            "taken back before its restart"
        );
        // One question per window: the network is not flooded while the printer restarts.
        assert!(
            module.questions() <= 15,
            "asked {} times",
            module.questions()
        );
    }

    #[tokio::test]
    async fn one_question_lost_right_after_the_save_is_not_taken_for_the_restart() {
        let after_save = AfterSave {
            loses_first_question: true,
            ..restarting_into(None)
        };
        let module = zywell_module_with_settings(bytes(FACTORY_REPLY), after_save).await;

        let outcome = ZYWELL
            .switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK)
            .await;

        // It never comes back: the only answers in automatic were the ones before its restart.
        assert!(
            matches!(outcome, Err(PeripheralError::Unreachable(_))),
            "{outcome:?}"
        );
    }

    #[tokio::test]
    async fn a_printer_that_restarts_but_comes_back_at_its_fixed_address_is_an_error() {
        // A module whose firmware takes the save but not its DHCP byte.
        let still_fixed = restarting_into(Some(bytes(FACTORY_REPLY)));
        let module = zywell_module_with_settings(bytes(FACTORY_REPLY), still_fixed).await;

        let outcome = ZYWELL
            .switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK)
            .await;

        assert!(
            matches!(outcome, Err(PeripheralError::Unreachable(_))),
            "{outcome:?}"
        );
    }

    #[tokio::test]
    async fn a_printer_that_does_not_come_back_from_its_restart_is_an_error() {
        let module = zywell_module_with_settings(bytes(FACTORY_REPLY), restarting_into(None)).await;

        let outcome = ZYWELL
            .switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK)
            .await;

        assert!(
            matches!(outcome, Err(PeripheralError::Unreachable(_))),
            "{outcome:?}"
        );
        assert_eq!(module.saves().len(), 1);
    }

    #[tokio::test]
    async fn a_printer_that_misses_the_save_and_stays_at_its_fixed_address_is_an_error() {
        // A datagram can be lost: the printer goes on answering with its old settings.
        let module = zywell_module_answering(bytes(FACTORY_REPLY)).await;

        let outcome = ZYWELL
            .switch_to_automatic_at(module, IGGUAL_MAC, QUICK)
            .await;

        assert!(
            matches!(outcome, Err(PeripheralError::Unreachable(_))),
            "{outcome:?}"
        );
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

        let outcome = ZYWELL
            .switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK)
            .await;

        assert!(
            matches!(outcome, Err(PeripheralError::Unreachable(_))),
            "{outcome:?}"
        );
    }

    #[tokio::test]
    async fn a_printer_already_in_automatic_is_not_restarted() {
        let module =
            zywell_module_with_settings(IGGUAL_REPLY.to_vec(), restarting_into(None)).await;

        let printer = ZYWELL
            .switch_to_automatic_at(module.address, IGGUAL_MAC, QUICK)
            .await
            .unwrap();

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

        let outcome = ZYWELL
            .switch_to_automatic_at(module.address, "00:11:22:33:44:55", QUICK)
            .await;

        assert!(
            matches!(outcome, Err(PeripheralError::Unreachable(_))),
            "{outcome:?}"
        );
        assert!(module.saves().is_empty(), "another printer was restarted");
    }

    #[tokio::test]
    async fn a_mac_written_in_lower_case_or_with_dashes_is_the_same_printer() {
        let module = zywell_module_with_settings(
            bytes(FACTORY_REPLY),
            restarting_into(Some(IGGUAL_REPLY.to_vec())),
        )
        .await;

        let printer = ZYWELL
            .switch_to_automatic_at(module.address, "00-52-2c-aa-32-c5", QUICK)
            .await
            .unwrap();

        assert_eq!(printer.mac, IGGUAL_MAC);
        assert_eq!(module.saves().len(), 1);
    }

    #[tokio::test]
    async fn a_printer_at_its_factory_address_is_found_to_set_up() {
        let module = zywell_module_answering(bytes(FACTORY_REPLY)).await;

        let found = ZYWELL.find_to_set_up(module, QUICK.answer).await.unwrap();

        let at_factory = PrinterToSetUp {
            mac: IGGUAL_MAC.into(),
            ip: "127.0.0.1".into(),
            automatic: false,
        };
        assert_eq!(found, [at_factory]);
    }

    #[tokio::test]
    async fn a_printer_already_in_automatic_is_found_as_such() {
        let module = zywell_module_answering(IGGUAL_REPLY.to_vec()).await;

        let found = ZYWELL.find_to_set_up(module, QUICK.answer).await.unwrap();

        assert!(found.iter().all(|printer| printer.automatic), "{found:?}");
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[tokio::test]
    async fn an_answer_without_its_settings_is_not_a_printer_to_set_up() {
        let module = zywell_module_answering(IGGUAL_REPLY[..40].to_vec()).await;

        let found = ZYWELL.find_to_set_up(module, QUICK.answer).await.unwrap();

        assert!(found.is_empty(), "{found:?}");
    }

    #[tokio::test]
    async fn a_question_that_cannot_leave_the_device_is_an_error_not_an_empty_list() {
        // An IPv6 address from an IPv4 socket: the system refuses to send it.
        let nowhere: SocketAddr = "[::1]:1460".parse().unwrap();

        let outcome = ZYWELL.find_to_set_up(nowhere, QUICK.answer).await;

        assert!(
            matches!(outcome, Err(PeripheralError::Io(_))),
            "{outcome:?}"
        );
    }

    #[tokio::test]
    async fn the_printers_that_answer_are_found_with_their_mac_and_address() {
        let module = zywell_module_answering(IGGUAL_REPLY.to_vec()).await;

        let found = ZYWELL.find(&[module], Duration::from_millis(500)).await;

        assert_eq!(
            found,
            [AnnouncedPrinter {
                mac: "00:52:2C:AA:32:C5".into(),
                ip: "127.0.0.1".into()
            }]
        );
    }

    #[tokio::test]
    async fn a_printer_asked_twice_is_found_once() {
        let module = zywell_module_answering(IGGUAL_REPLY.to_vec()).await;

        let found = ZYWELL
            .find(&[module, module], Duration::from_millis(500))
            .await;

        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[tokio::test]
    async fn with_nobody_answering_the_search_ends_with_its_window() {
        let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let started = std::time::Instant::now();

        let found = ZYWELL
            .find(&[silent.local_addr().unwrap()], Duration::from_millis(200))
            .await;

        assert!(found.is_empty());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "took {:?}",
            started.elapsed()
        );
    }
}
