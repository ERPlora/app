//! Cash drawer: the ESC/POS kick, sent through the printer it hangs from.
//! Ported from `bridge/ERPlora-Bridge-desktop/erplora_bridge/hardware/drawer.py`.

use crate::print_target::NetworkTarget;
use crate::queue::PrintQueue;
use crate::Result;

/// `ESC p 0 25 50` — pulse on pin 2 of the DK connector (the default).
pub const KICK_PIN_2: &[u8] = &[0x1b, 0x70, 0x00, 0x19, 0x32];

/// `ESC p 1 25 50` — pulse on pin 5.
pub const KICK_PIN_5: &[u8] = &[0x1b, 0x70, 0x01, 0x19, 0x32];

/// The kick for `pin`: 2 is pin 2, any other is pin 5, as in the Python bridge.
pub fn kick_command(pin: u8) -> &'static [u8] {
    if pin == 2 {
        KICK_PIN_2
    } else {
        KICK_PIN_5
    }
}

/// Opens the drawer wired to the network printer at `target`. The kick takes its turn in that
/// printer's lane like any job, so it never lands in the middle of a ticket being printed.
pub async fn open_drawer(queue: &PrintQueue, target: &NetworkTarget, pin: u8) -> Result<()> {
    queue.print(target, kick_command(pin)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::RetryPolicy;
    use crate::test_support::{unreachable_target, GatedPrinter, MockPrinter};
    use std::sync::Arc;
    use std::time::Duration;

    fn queue() -> PrintQueue {
        PrintQueue::new(RetryPolicy { backoff_ms: 10, ..RetryPolicy::default() })
    }

    /// **The right pin on the wire, not just in the constant.** The drawer is a relay on the
    /// printer's DK connector: if the pulse goes out on the other pin the drawer simply does **not**
    /// open and no error says so — the cashier is left with the money in hand.
    #[tokio::test]
    async fn opening_the_drawer_puts_the_pin_2_kick_on_the_wire() {
        let mock = MockPrinter::start().await;

        open_drawer(&queue(), &mock.target, 2).await.expect("the kick is sent");

        assert_eq!(
            mock.captured_bytes().await,
            KICK_PIN_2,
            "pin 2 must put `ESC p 0 25 50` on the printer's socket"
        );
        assert!(mock.accepted(), "the connection to the target was opened");
    }

    /// The other wiring of the same connector. Both pins exist because the drawer's maker picks
    /// one: sending the pin 2 pulse to a drawer wired to pin 5 is exactly the silent failure above.
    #[tokio::test]
    async fn a_drawer_wired_to_pin_5_gets_the_pin_5_kick() {
        let mock = MockPrinter::start().await;

        open_drawer(&queue(), &mock.target, 5).await.expect("the kick is sent");

        assert_eq!(mock.captured_bytes().await, KICK_PIN_5);
    }

    /// Any pin other than 2 is pin 5, as in Python (`if pin == 2 … else`). Pinned here so that an
    /// unexpected `pin: Option<u8>` from the page does not silently change the wire.
    #[test]
    fn any_pin_other_than_2_is_the_pin_5_kick() {
        assert_eq!(kick_command(2), KICK_PIN_2);
        for other in [0u8, 1, 3, 5, 255] {
            assert_eq!(kick_command(other), KICK_PIN_5, "pin {other}");
        }
    }

    /// **A switched-off printer is an error, not a silent `Ok`.** `erplora_open_drawer` hands this
    /// `Result` to the page; swallowing it would have the screen say «drawer open» with the drawer
    /// shut.
    #[tokio::test]
    async fn an_unreachable_printer_fails_instead_of_reporting_success() {
        let err = open_drawer(&queue(), &unreachable_target(), 2)
            .await
            .expect_err("a closed target cannot open any drawer");
        assert_eq!(err.code(), "printer_unreachable", "got {err}");
    }

    /// **A kick never lands in the middle of a ticket for the same printer.** Its five bytes inside
    /// a receipt would print as garbage and open the drawer halfway through the ticket; it waits
    /// for the ticket to finish and goes right after it.
    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "Winsock buffers the whole payload of a non-blocking send: the ticket never holds the printer"
    )]
    async fn a_kick_waits_for_the_ticket_the_printer_is_printing() {
        let printer = GatedPrinter::start().await;
        let queue = Arc::new(queue());
        let ticket = vec![b'T'; 16 * 1024 * 1024];
        let printing = tokio::spawn({
            let (queue, target, ticket) = (queue.clone(), printer.target.clone(), ticket.clone());
            async move { queue.print(&target, &ticket).await }
        });
        printer.wait_for_connections(1).await;

        let kick = tokio::spawn({
            let (queue, target) = (queue.clone(), printer.target.clone());
            async move { open_drawer(&queue, &target, 2).await }
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(printer.accepted(), 1, "the kick connected while the ticket was half-written");

        printer.release();
        printing.await.unwrap().expect("the ticket printed");
        kick.await.unwrap().expect("the drawer opened");
        assert_eq!(printer.jobs(2).await, vec![ticket, KICK_PIN_2.to_vec()]);
    }
}
