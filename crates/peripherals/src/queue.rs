//! Network print queue: one lane per printer address. Jobs for the same printer take turns in the
//! order they arrived, so their bytes never mix on the wire, and a printer that is off or slow
//! holds up only its own jobs. Only a job that never reached the printer is sent again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use crate::print_target::NetworkTarget;
use crate::{PeripheralError, Result};

/// Retry policy plus the per-attempt deadlines that keep a job from ever waiting on the OS network
/// timeouts.
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub backoff_ms: u64,
    /// Deadline for the TCP `connect` of a single attempt. Without it, a printer that absorbs
    /// the SYN — loose cable, IP that is no longer hers, filtered port — holds its lane for the OS
    /// connect timeout (tens of seconds). A LAN printer that is up answers in milliseconds.
    pub connect_timeout_ms: u64,
    /// Deadline for writing the payload once connected. A printer that accepts the connection
    /// and then wedges (never reads) would otherwise hold its lane until TCP retransmission
    /// gives up, which takes minutes.
    pub write_timeout_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self { max_attempts: 3, backoff_ms: 2000, connect_timeout_ms: 3000, write_timeout_ms: 10_000 }
    }
}

/// The printers with a job printing or waiting, by address. A printer with nothing to print has
/// no entry: the last job to leave its lane removes it.
type Lanes = Mutex<HashMap<String, LaneEntry>>;

#[derive(Default)]
struct LaneEntry {
    /// Tokio's mutex hands the lock out in the order it was asked for: that order is the queue.
    turn: Arc<tokio::sync::Mutex<()>>,
    jobs: usize,
}

/// Sends jobs to network printers over their raw TCP socket, retrying by the policy.
pub struct PrintQueue {
    policy: RetryPolicy,
    lanes: Lanes,
}

impl PrintQueue {
    pub fn new(policy: RetryPolicy) -> Self {
        Self { policy, lanes: Lanes::default() }
    }

    /// Prints `payload` on the printer at `target`, after the jobs already printing or waiting for
    /// it, and answers with what happened to the paper: `Ok` once the printer took every byte,
    /// [`PeripheralError::Unreachable`] when no attempt reached it, and
    /// [`PeripheralError::OutcomeUnknown`] when the connection failed with part of the job sent.
    pub async fn print(&self, target: &NetworkTarget, payload: &[u8]) -> Result<()> {
        let lane = Lane::join(&self.lanes, target.socket_addr());
        let _turn = lane.turn.lock().await;
        self.deliver(target, payload).await
    }

    /// Retries only what never reached the printer: once a byte of the job is on the socket the
    /// paper may already be out, and sending it whole again would print it twice.
    async fn deliver(&self, target: &NetworkTarget, payload: &[u8]) -> Result<()> {
        let mut attempt = 1;
        loop {
            match self.send_once(target, payload).await {
                Ok(()) => return Ok(()),
                Err(Undelivered::PartlySent(why)) => {
                    return Err(PeripheralError::OutcomeUnknown(why))
                }
                Err(Undelivered::NothingSent(why)) if attempt >= self.policy.max_attempts => {
                    return Err(PeripheralError::Unreachable(why))
                }
                Err(Undelivered::NothingSent(why)) => {
                    tracing::debug!(attempt, error = %why, "retrying print job");
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(self.policy.backoff_ms)).await;
                }
            }
        }
    }

    /// One attempt, within its own deadlines. A finished job is flushed and its connection closed,
    /// so the printer sees where it ends.
    async fn send_once(
        &self,
        target: &NetworkTarget,
        payload: &[u8],
    ) -> std::result::Result<(), Undelivered> {
        let addr = target.socket_addr();
        let mut stream = self.connect(&addr).await.map_err(Undelivered::NothingSent)?;
        let mut sent = 0;
        let written = tokio::time::timeout(
            Duration::from_millis(self.policy.write_timeout_ms),
            write_and_close(&mut stream, payload, &mut sent),
        )
        .await;
        let why = match written {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(e)) => format!("{addr}: {e}"),
            // Accepted the connection and then stopped reading.
            Err(_elapsed) => {
                format!("{addr}: write timed out after {} ms", self.policy.write_timeout_ms)
            }
        };
        Err(Undelivered::after(why, sent, payload.len()))
    }

    async fn connect(&self, addr: &str) -> std::result::Result<TcpStream, String> {
        let deadline = Duration::from_millis(self.policy.connect_timeout_ms);
        match tokio::time::timeout(deadline, TcpStream::connect(addr)).await {
            Ok(Ok(stream)) => Ok(stream),
            Ok(Err(e)) => Err(format!("{addr}: {e}")),
            // The connect was absorbed (loose cable, stale IP, filtered port).
            Err(_elapsed) => Err(format!(
                "{addr}: connect timed out after {} ms",
                self.policy.connect_timeout_ms
            )),
        }
    }
}

/// A job's place in its printer's lane. Leaving it, done or cancelled, removes the lane when no
/// other job is printing or waiting there.
struct Lane<'q> {
    lanes: &'q Lanes,
    key: String,
    turn: Arc<tokio::sync::Mutex<()>>,
}

impl<'q> Lane<'q> {
    fn join(lanes: &'q Lanes, key: String) -> Self {
        let mut map = lanes.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = map.entry(key.clone()).or_default();
        entry.jobs += 1;
        let turn = entry.turn.clone();
        Self { lanes, key, turn }
    }
}

impl Drop for Lane<'_> {
    fn drop(&mut self) {
        let mut map = self.lanes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = map.get_mut(&self.key) {
            entry.jobs -= 1;
            if entry.jobs == 0 {
                map.remove(&self.key);
            }
        }
    }
}

/// Why an attempt did not deliver its job.
#[derive(Debug)]
enum Undelivered {
    /// Nothing reached the socket: sending again cannot print the job twice.
    NothingSent(String),
    /// Some of the job reached the socket before the failure.
    PartlySent(String),
}

impl Undelivered {
    /// A write that failed with `sent` of `total` bytes on the socket.
    fn after(why: String, sent: usize, total: usize) -> Self {
        if sent == 0 {
            Self::NothingSent(why)
        } else {
            Self::PartlySent(format!("{why}, after {sent} of {total} bytes"))
        }
    }
}

/// Writes the whole payload, counting in `sent` what the socket took, then flushes and closes the
/// sending side.
async fn write_and_close(
    stream: &mut TcpStream,
    payload: &[u8],
    sent: &mut usize,
) -> std::io::Result<()> {
    while *sent < payload.len() {
        match stream.write(&payload[*sent..]).await? {
            0 => return Err(std::io::ErrorKind::WriteZero.into()),
            n => *sent += n,
        }
    }
    stream.flush().await?;
    stream.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::escpos::{self, DocumentType};
    use crate::test_support::{GatedPrinter, MockPrinter};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    /// Fast retries: tests must not pay the 2 s production backoff. Deadlines stay generous so
    /// only the black-hole tests, which set their own tight values, exercise them.
    fn fast_policy(max_attempts: u32) -> RetryPolicy {
        RetryPolicy {
            max_attempts,
            backoff_ms: 10,
            connect_timeout_ms: 1000,
            write_timeout_ms: 1000,
        }
    }

    /// Larger than what loopback socket buffers absorb, so writing it really waits on the printer.
    fn ticket_bigger_than_the_socket_buffers(byte: u8) -> Vec<u8> {
        vec![byte; 16 * 1024 * 1024]
    }

    /// A "black hole" printer: a local address whose SYNs are absorbed — neither accepted nor
    /// refused — so a bare `connect` against it hangs until some deadline fires. Models a printer
    /// that absorbs the connect (loose cable, stale IP, filtered port) without hardware. Keep the
    /// value alive: dropping it frees the port again.
    ///
    /// No single loopback trick absorbs on every kernel: macOS drops the SYN to a
    /// bound socket that does not listen but resets a connect to a saturated backlog; Linux
    /// does the opposite. So `start` builds the first shape and keeps it only if a probe
    /// connect really hangs, and falls back to the second one otherwise.
    struct BlackHolePrinter {
        target: NetworkTarget,
        _hole: BlackHole,
    }

    enum BlackHole {
        /// Bound but not listening: macOS drops the SYN.
        Unlistened { _socket: tokio::net::TcpSocket },
        /// A listener whose backlog is full and never accepts: Linux drops further SYNs.
        SaturatedBacklog { _listener: TcpListener, _guards: Vec<TcpStream> },
    }

    impl BlackHolePrinter {
        const PROBE: Duration = Duration::from_millis(150);

        async fn start() -> Self {
            let socket = tokio::net::TcpSocket::new_v4().unwrap();
            socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
            let addr = socket.local_addr().unwrap();
            if Self::absorbs(addr).await {
                return Self::at(addr, BlackHole::Unlistened { _socket: socket });
            }

            let listener = socket.listen(1).unwrap();
            let mut guards = Vec::new();
            for _ in 0..4 {
                match tokio::time::timeout(Self::PROBE, TcpStream::connect(addr)).await {
                    Ok(Ok(stream)) => guards.push(stream),
                    // The backlog is full: this connect already hangs, the hole is ready.
                    _ => break,
                }
            }
            Self::at(addr, BlackHole::SaturatedBacklog { _listener: listener, _guards: guards })
        }

        async fn absorbs(addr: std::net::SocketAddr) -> bool {
            tokio::time::timeout(Self::PROBE, TcpStream::connect(addr)).await.is_err()
        }

        fn at(addr: std::net::SocketAddr, hole: BlackHole) -> Self {
            Self {
                target: NetworkTarget {
                    host: addr.ip().to_string(),
                    port: addr.port(),
                },
                _hole: hole,
            }
        }
    }

    /// A printer that is switched off but keeps its address. The socket is bound, so no other
    /// socket can take the port, yet it does not listen, so no connect gets through (Linux
    /// refuses it, macOS drops the SYN) — what a powered-off printer on the LAN does. `switch_on`
    /// listens on that same socket, so the port never goes back to the OS in between.
    struct SwitchedOffPrinter {
        socket: tokio::net::TcpSocket,
        addr: std::net::SocketAddr,
        target: NetworkTarget,
    }

    impl SwitchedOffPrinter {
        fn new() -> Self {
            let socket = tokio::net::TcpSocket::new_v4().unwrap();
            socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
            let addr = socket.local_addr().unwrap();
            Self {
                socket,
                addr,
                target: NetworkTarget {
                    host: addr.ip().to_string(),
                    port: addr.port(),
                },
            }
        }

        fn switch_on(self) -> TcpListener {
            self.socket.listen(16).expect("listen on the reserved port")
        }
    }

    /// A switched-on printer serves EVERY connection, as a real one does, and hands back the bytes
    /// of the first one that brought any. One that arrives empty — the late handshake of an
    /// attempt that already gave up — is neither the job nor a reason to switch off again: a
    /// printer that served ONE connection and then closed its port would turn it into a lost job
    /// (app#3). The listener comes back still switched on, so the test can check what else
    /// reached the paper afterwards.
    async fn serve_until_a_job(listener: TcpListener) -> (Vec<u8>, TcpListener) {
        loop {
            let (mut sock, _) = listener.accept().await.expect("the printer accepts");
            let mut buf = Vec::new();
            let _ = sock.read_to_end(&mut buf).await;
            if !buf.is_empty() {
                return (buf, listener);
            }
        }
    }

    /// What the switched-on printer receives AFTER the job is on paper, within `wait`: a second
    /// copy of the job is a ticket printed twice, which a printer that accepts once and switches
    /// off could not tell from one. Empty handshakes (attempts that gave up) are not paper.
    async fn printed_afterwards(printer: &TcpListener, wait: Duration) -> Option<Vec<u8>> {
        tokio::time::timeout(wait, async {
            loop {
                let (mut sock, _) = printer.accept().await.expect("the printer accepts");
                let mut buf = Vec::new();
                let _ = sock.read_to_end(&mut buf).await;
                if !buf.is_empty() {
                    return buf;
                }
            }
        })
        .await
        .ok()
    }

    /// **What is printed reaches the printer byte for byte**, and the caller hears it only then:
    /// if the payload is mangled or lost, nobody notices until they look at the paper.
    #[tokio::test]
    async fn a_printed_job_reaches_the_printer_byte_for_byte() {
        let mock = MockPrinter::start().await;
        let queue = PrintQueue::new(fast_policy(3));

        queue.print(&mock.target, b"hello escpos").await.expect("a printer that takes the bytes");

        assert_eq!(mock.captured_bytes().await, b"hello escpos");
        assert!(mock.accepted(), "the connection to the printer was opened");
    }

    /// A real receipt rendered by `escpos` survives the whole trip: the `GS V 1` cut and the
    /// business name (cp437) have to leave through the wire, not just the renderer.
    #[tokio::test]
    async fn a_rendered_receipt_travels_whole_including_the_paper_cut() {
        let mock = MockPrinter::start().await;
        let queue = PrintQueue::new(fast_policy(3));

        let bytes = escpos::render_document(
            DocumentType::Receipt,
            &serde_json::json!({
                "business_name": "Bar Pepe",
                "receipt_id": "T-001",
                "items": [{ "name": "Cafe", "quantity": 2, "total": 3.0 }],
                "total": 3.0,
            }),
        )
        .expect("a well-formed receipt renders");
        queue.print(&mock.target, &bytes).await.expect("printed");

        let got = mock.captured_bytes().await;
        assert!(
            got.windows(3).any(|w| w == [0x1d, 0x56, 0x01]),
            "without the cut, the next ticket comes out stuck to this one"
        );
        assert!(
            got.windows(8).any(|w| w == b"Bar Pepe"),
            "the business name must reach the paper"
        );
    }

    /// The switched-off printer is a real off printer AND keeps its address: while off, a connect
    /// does not get through and no other socket can take the port; once switched on, the very same
    /// address accepts. Rebinding a dropped port instead would let a parallel test grab it in
    /// between and fail with `AddrInUse`.
    #[tokio::test]
    async fn a_switched_off_printer_refuses_connections_and_keeps_its_port() {
        let printer = SwitchedOffPrinter::new();
        let addr = printer.addr;

        // Linux refuses the connect outright; macOS drops the SYN. Either way it never connects.
        let off = tokio::time::timeout(Duration::from_millis(200), TcpStream::connect(addr)).await;
        assert!(
            !matches!(off, Ok(Ok(_))),
            "an off printer must not take the connection, got {off:?}"
        );
        let stolen = TcpListener::bind(addr)
            .await
            .expect_err("the port stays reserved");
        assert_eq!(stolen.kind(), std::io::ErrorKind::AddrInUse);

        let listener = printer.switch_on();
        let (connected, accepted) = tokio::join!(TcpStream::connect(addr), listener.accept());
        connected.expect("a switched-on printer accepts on the same address");
        accepted.expect("and the listener sees the connection");
    }

    /// **A printer switched off for a moment does not lose the job.** The first attempt fails with
    /// the port closed (nothing was sent, so trying again is safe) and a later one, with the
    /// printer back, delivers. Without it a ticket is lost every time someone trips over the cable.
    #[tokio::test]
    async fn a_printer_that_comes_back_still_gets_its_job() {
        // Off for longer than one attempt's connect deadline, so the first attempt FAILS while the
        // printer is off on every kernel: Linux refuses the connect; macOS drops the SYN and the
        // deadline gives up. With a deadline longer than the time off, macOS keeps that first SYN
        // pending and delivers it on a retransmission: the job prints without a single retry, and
        // a queue that never retries would pass this test there (app#3).
        const CONNECT_DEADLINE_MS: u64 = 100;
        const OFF_FOR: Duration = Duration::from_millis(300);
        let printer = SwitchedOffPrinter::new();
        let (addr, target) = (printer.addr, printer.target.clone());
        let revive = tokio::spawn(async move {
            tokio::time::sleep(OFF_FOR).await;
            let listener = printer.switch_on();
            // An attempt that gave up just as the printer came back can still finish its
            // handshake: its connection reaches the printer EMPTY, and first — on macOS a connect
            // deadline can race a SYN retransmission that way (app#3). Knock that way on purpose,
            // so every run meets it.
            let knock = TcpStream::connect(addr).await;
            drop(knock.expect("the switched-on printer answers"));
            serve_until_a_job(listener).await
        });

        // Deterministic by ORDER, not by speed: the job and the printer share this test's one
        // thread (`#[tokio::test]` is current-thread) and its timer, which fires deadlines in
        // order. The printer's 300 ms falls after the first attempt's 100 ms deadline and before
        // the 49 back-offs of 20 ms (980 ms) the queue waits at least before giving up, however
        // late a loaded runner wakes the thread.
        let queue = PrintQueue::new(RetryPolicy {
            max_attempts: 50,
            backoff_ms: 20,
            connect_timeout_ms: CONNECT_DEADLINE_MS,
            write_timeout_ms: 1000,
        });
        queue.print(&target, b"resilient job").await.expect("printed after the recovery");

        let (paper, printer) = revive.await.unwrap();
        assert_eq!(
            paper,
            b"resilient job".to_vec(),
            "and the delivered payload is the original, not one truncated by the failed attempts"
        );
        // And ONCE: a queue that went on sending after the success would hand the printer a
        // second copy.
        assert_eq!(
            printed_afterwards(&printer, Duration::from_millis(50)).await,
            None,
            "and nothing else reaches the paper: the job prints only once"
        );
    }

    /// **A switched-off printer is an error for whoever printed**, with the stable unreachable
    /// code the shell maps to «not printed» and a reason in the message.
    #[tokio::test]
    async fn printing_to_a_switched_off_printer_fails_for_the_caller() {
        let printer = SwitchedOffPrinter::new();
        let queue = PrintQueue::new(RetryPolicy { connect_timeout_ms: 100, ..fast_policy(2) });

        let err = queue
            .print(&printer.target, b"ticket")
            .await
            .expect_err("a ticket that never reached the printer cannot be reported as printed");

        assert_eq!(err.code(), "printer_unreachable", "got {err}");
        assert!(err.to_string().contains(&printer.target.socket_addr()), "it says which printer: {err}");
    }

    /// The policy is **honoured**: with `max_attempts: 1` there is no retry. Pinning it stops a
    /// miscounted loop from turning one attempt into three (or the default of 3 into one, which
    /// would remove the recovery tested above).
    ///
    /// Measured against the backoff, not against a fixed 10 ms: a retry is only visible as the
    /// backoff it waits. On Windows a refused loopback connect is not instant (the stack retries
    /// the SYN), so the single attempt alone takes about a second there. A long backoff keeps the
    /// test about the retry, not about how fast each OS says «refused».
    #[tokio::test]
    async fn a_single_attempt_policy_does_not_retry() {
        let printer = SwitchedOffPrinter::new();
        let policy = RetryPolicy { backoff_ms: 10_000, connect_timeout_ms: 100, ..fast_policy(1) };
        let backoff = Duration::from_millis(policy.backoff_ms);
        let queue = PrintQueue::new(policy);
        let started = Instant::now();

        let printed = queue.print(&printer.target, b"one shot").await;

        assert!(matches!(printed, Err(PeripheralError::Unreachable(_))), "got {printed:?}");
        assert!(
            started.elapsed() < backoff,
            "a single attempt must not wait any backoff (took {:?}, backoff {backoff:?})",
            started.elapsed()
        );
    }

    /// The black hole really absorbs the connect on this OS: neither accepted nor
    /// refused. If it resets instead, the deadline tests below go green or red for the wrong
    /// reason — a fast `ConnectionReset` never exercises `connect_timeout_ms`.
    #[tokio::test]
    async fn the_black_hole_printer_absorbs_the_connect() {
        let hole = BlackHolePrinter::start().await;
        let addr = hole.target.socket_addr();
        let probe =
            tokio::time::timeout(Duration::from_millis(300), TcpStream::connect(&addr)).await;
        assert!(probe.is_err(), "a black hole must leave the connect hanging, got {probe:?}");
    }

    /// **The connect deadline is the queue's own, not the OS one.** Against a printer that absorbs
    /// the connection without accepting or refusing it, an attempt gives up within its configured
    /// deadline, and as an attempt that sent nothing: trying again is safe.
    #[tokio::test]
    async fn an_attempt_gives_up_within_its_own_connect_deadline() {
        let hole = BlackHolePrinter::start().await;
        let queue = PrintQueue::new(RetryPolicy { connect_timeout_ms: 100, ..fast_policy(1) });

        let started = Instant::now();
        let result = tokio::time::timeout(Duration::from_secs(2), queue.send_once(&hole.target, b"stuck"))
            .await
            .expect("an attempt must give up within its own connect deadline, not the OS one");

        assert!(matches!(result, Err(Undelivered::NothingSent(_))), "got {result:?}");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "the 100 ms deadline must bound the attempt (took {:?})",
            started.elapsed()
        );
    }

    /// A write that fails before the socket took a byte sent nothing, so it may be tried again;
    /// one byte on the socket is enough for the paper to be in doubt.
    #[test]
    fn a_failed_write_is_safe_to_retry_only_with_nothing_on_the_socket() {
        let why = || "reset".to_string();
        assert!(matches!(Undelivered::after(why(), 0, 512), Undelivered::NothingSent(_)));
        match Undelivered::after(why(), 1, 512) {
            Undelivered::PartlySent(message) => assert!(message.contains("1 of 512"), "{message}"),
            other => panic!("one byte on the socket is not «nothing sent»: {other:?}"),
        }
    }

    /// **A printer that accepts, takes part of the ticket and wedges is not sent it again.** The
    /// write has its own deadline, so the lane is not held for minutes; and since part of the
    /// ticket may be on the paper, the caller hears that nobody can tell whether it came out, and
    /// the printer sees one connection however many attempts the policy allows.
    ///
    /// Not on Windows: there the premise does not hold. Winsock takes the whole 16 MiB of a
    /// non-blocking send into its own buffers while the peer reads nothing, so the write returns
    /// `Ok` and no stall exists for the deadline to cut. The deadline is the same code on every OS
    /// and Linux and macOS still exercise it.
    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "Winsock buffers the whole payload of a non-blocking send: the write never stalls"
    )]
    async fn a_wedged_printer_that_took_part_of_the_ticket_is_not_sent_it_again() {
        let printer = GatedPrinter::start().await;
        let queue = PrintQueue::new(RetryPolicy { write_timeout_ms: 100, ..fast_policy(3) });

        let err = tokio::time::timeout(
            Duration::from_secs(2),
            queue.print(&printer.target, &ticket_bigger_than_the_socket_buffers(0x20)),
        )
        .await
        .expect("the write must give up within its own deadline, not the OS retransmission one")
        .expect_err("a ticket the printer stopped reading is not a printed one");

        assert_eq!(err.code(), "print_outcome_unknown", "got {err}");
        assert_eq!(printer.accepted(), 1, "the ticket was sent again");
    }

    /// A printer that takes the first `after` bytes of every job and then drops the connection with
    /// the rest unread, which makes its side answer with a reset: what a printer does when it jams
    /// or loses power halfway through a ticket. Counts the connections it was offered.
    async fn printer_that_resets_after(after: usize) -> (NetworkTarget, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let connections = Arc::new(AtomicUsize::new(0));
        let counted = connections.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                counted.fetch_add(1, Ordering::SeqCst);
                let mut head = vec![0u8; after];
                let _ = sock.read_exact(&mut head).await;
            }
        });
        (NetworkTarget { host: addr.ip().to_string(), port: addr.port() }, connections)
    }

    /// **A ticket cut halfway is never sent again on its own.** Part of it may already be on the
    /// paper; sending it whole again prints it twice. The caller hears that nobody can tell whether
    /// it came out, so a person decides.
    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "Winsock buffers the whole payload of a non-blocking send: the write never meets the reset"
    )]
    async fn a_printer_that_resets_halfway_through_a_ticket_is_not_sent_it_again() {
        let (target, connections) = printer_that_resets_after(1024).await;
        let queue = PrintQueue::new(fast_policy(3));

        let err = queue
            .print(&target, &ticket_bigger_than_the_socket_buffers(0x20))
            .await
            .expect_err("a reset in the middle of the ticket is not a printed ticket");

        assert_eq!(err.code(), "print_outcome_unknown", "got {err}");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(connections.load(Ordering::SeqCst), 1, "the ticket was sent again");
    }

    // ── One lane per printer ─────────────────────────────────────────────────────────────────

    /// **Jobs for one printer never overlap and keep their order**, however many callers print at
    /// once: while a ticket is half-written the next ones do not even connect, and once it is done
    /// they follow in the order they were asked for.
    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "Winsock buffers the whole payload of a non-blocking send: the first job never holds the printer"
    )]
    async fn jobs_for_one_printer_never_overlap_and_keep_their_order() {
        let printer = GatedPrinter::start().await;
        let queue = Arc::new(PrintQueue::new(RetryPolicy { write_timeout_ms: 5000, ..fast_policy(3) }));
        let first = ticket_bigger_than_the_socket_buffers(b'A');
        let print = |payload: Vec<u8>| {
            let (queue, target) = (queue.clone(), printer.target.clone());
            tokio::spawn(async move { queue.print(&target, &payload).await })
        };

        let mut printing = vec![print(first.clone())];
        printer.wait_for_connections(1).await;
        for next in [b"second ticket".to_vec(), b"third ticket".to_vec()] {
            printing.push(print(next));
            // Lets the job ask for its turn before the next one does.
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(printer.accepted(), 1, "a job connected while another was half-written");

        printer.release();
        for job in printing {
            job.await.unwrap().expect("printed");
        }
        assert_eq!(
            printer.jobs(3).await,
            vec![first, b"second ticket".to_vec(), b"third ticket".to_vec()]
        );
    }

    /// The same turns hold for a printer that never answers, on every system: the second job only
    /// starts trying once the first one ran out of attempts.
    #[tokio::test]
    async fn jobs_for_a_printer_that_never_answers_wait_their_turn() {
        let hole = BlackHolePrinter::start().await;
        let queue = Arc::new(PrintQueue::new(RetryPolicy { connect_timeout_ms: 150, ..fast_policy(2) }));
        let started = Instant::now();

        let first = tokio::spawn({
            let (queue, target) = (queue.clone(), hole.target.clone());
            async move { queue.print(&target, b"first").await }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        let second = queue.print(&hole.target, b"second").await;

        assert!(matches!(first.await.unwrap(), Err(PeripheralError::Unreachable(_))));
        assert!(matches!(second, Err(PeripheralError::Unreachable(_))));
        assert!(
            started.elapsed() >= Duration::from_millis(600),
            "two jobs of two 150 ms attempts each, one after the other (took {:?})",
            started.elapsed()
        );
    }

    /// **A printer that never answers does not hold up another printer's ticket**: the bar's
    /// printer being unplugged must not leave the kitchen waiting out its retries.
    #[tokio::test]
    async fn a_dead_printer_does_not_hold_up_another_printers_job() {
        let hole = BlackHolePrinter::start().await;
        let mock = MockPrinter::start().await;
        let queue = Arc::new(PrintQueue::new(RetryPolicy { connect_timeout_ms: 2000, ..fast_policy(3) }));

        let dead = tokio::spawn({
            let (queue, target) = (queue.clone(), hole.target.clone());
            async move { queue.print(&target, b"never lands").await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;

        tokio::time::timeout(Duration::from_secs(1), queue.print(&mock.target, b"kitchen ticket"))
            .await
            .expect("the healthy printer's job must not wait behind the dead one")
            .expect("printed");
        assert_eq!(mock.captured_bytes().await, b"kitchen ticket");
        assert!(!dead.is_finished(), "the dead printer's job is still trying meanwhile");
        dead.abort();
    }

    /// **A printer with nothing to print keeps no lane**, also when a caller gave up waiting its
    /// turn: a till that has printed to many addresses over a day does not keep one per address.
    #[tokio::test]
    async fn a_printer_with_nothing_to_print_keeps_no_lane() {
        let (bar, kitchen) = (MockPrinter::start().await, MockPrinter::start().await);
        let queue = Arc::new(PrintQueue::new(RetryPolicy { connect_timeout_ms: 300, ..fast_policy(1) }));
        queue.print(&bar.target, b"bar").await.expect("printed");
        queue.print(&kitchen.target, b"kitchen").await.expect("printed");
        assert!(queue.lanes.lock().unwrap().is_empty(), "a lane outlived its jobs");

        let hole = BlackHolePrinter::start().await;
        let print = |payload: &'static [u8]| {
            let (queue, target) = (queue.clone(), hole.target.clone());
            tokio::spawn(async move { queue.print(&target, payload).await })
        };
        let (holding, waiting) = (print(b"first"), print(b"second"));
        tokio::time::sleep(Duration::from_millis(50)).await;
        waiting.abort();
        assert!(waiting.await.is_err(), "the waiting caller gave up");
        let _ = holding.await;
        assert!(queue.lanes.lock().unwrap().is_empty(), "a caller that gave up left its lane behind");
    }
}
