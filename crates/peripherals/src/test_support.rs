//! Fake printers for the crate's tests: local TCP listeners that model what a real one does on the
//! ESC/POS socket, without hardware.
//!
//! They live here, and not in each `mod tests`, because `drawer` (the kick), `queue` (sending with
//! retries) and `registry` (the watchdog's probe) all talk over the same socket. `#[cfg(test)]`: none
//! of it reaches the binary.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;

use crate::print_target::NetworkTarget;

/// A printer of a single job: accepts one connection, reads everything and closes.
pub(crate) struct MockPrinter {
    pub(crate) target: NetworkTarget,
    captured: Arc<tokio::sync::Mutex<Vec<u8>>>,
    accepted: Arc<AtomicBool>,
}

impl MockPrinter {
    /// Starts the listener on an ephemeral loopback port and spawns the acceptor.
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let captured = Arc::new(tokio::sync::Mutex::new(Vec::new()));
        let accepted = Arc::new(AtomicBool::new(false));

        let cap = captured.clone();
        let acc = accepted.clone();
        let target = target_of(&listener);
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                acc.store(true, Ordering::SeqCst);
                let mut buf = Vec::new();
                let _ = sock.read_to_end(&mut buf).await;
                *cap.lock().await = buf;
            }
            // The listener is dropped here: the port stops accepting.
        });

        Self { target, captured, accepted }
    }

    /// Waits (briefly) for the acceptor to read up to EOF and returns the bytes.
    pub(crate) async fn captured_bytes(&self) -> Vec<u8> {
        for _ in 0..200 {
            {
                let guard = self.captured.lock().await;
                if !guard.is_empty() {
                    return guard.clone();
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        self.captured.lock().await.clone()
    }

    /// Whether it accepted a connection.
    pub(crate) fn accepted(&self) -> bool {
        self.accepted.load(Ordering::SeqCst)
    }
}

/// A printer that takes every connection as it comes but reads none of them until
/// [`Self::release`]. A job larger than the socket buffers stays half-written meanwhile, so the
/// test knows a job is printing while it sends the next ones. Each connection's bytes are kept
/// apart, in the order the connections arrived.
pub(crate) struct GatedPrinter {
    pub(crate) target: NetworkTarget,
    accepted: Arc<AtomicUsize>,
    gate: tokio::sync::watch::Sender<bool>,
    jobs: ReadJobs,
}

/// Each connection read to the end, with its place in the order of arrival.
type ReadJobs = Arc<tokio::sync::Mutex<Vec<(usize, Vec<u8>)>>>;

impl GatedPrinter {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target = target_of(&listener);
        let accepted = Arc::new(AtomicUsize::new(0));
        let (gate, _) = tokio::sync::watch::channel(false);
        let jobs = ReadJobs::default();

        let (counted, opened, kept) = (accepted.clone(), gate.subscribe(), jobs.clone());
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let arrival = counted.fetch_add(1, Ordering::SeqCst);
                let (mut opened, kept) = (opened.clone(), kept.clone());
                tokio::spawn(async move {
                    let _ = opened.wait_for(|open| *open).await;
                    let mut buf = Vec::new();
                    let _ = sock.read_to_end(&mut buf).await;
                    kept.lock().await.push((arrival, buf));
                });
            }
        });

        Self { target, accepted, gate, jobs }
    }

    /// How many connections it has been offered so far.
    pub(crate) fn accepted(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }

    /// Waits until at least `count` connections arrived.
    pub(crate) async fn wait_for_connections(&self, count: usize) {
        for _ in 0..400 {
            if self.accepted() >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("only {} of {count} connections reached the printer", self.accepted());
    }

    /// Starts reading every connection, held or still to come.
    pub(crate) fn release(&self) {
        self.gate.send_replace(true);
    }

    /// The bytes of each connection, in the order the connections arrived, once `count` of them
    /// were read to the end.
    pub(crate) async fn jobs(&self, count: usize) -> Vec<Vec<u8>> {
        for _ in 0..600 {
            {
                let mut jobs = self.jobs.lock().await;
                if jobs.len() >= count {
                    jobs.sort_by_key(|(arrival, _)| *arrival);
                    return jobs.iter().map(|(_, bytes)| bytes.clone()).collect();
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the printer read fewer than {count} jobs");
    }
}

fn target_of(listener: &TcpListener) -> NetworkTarget {
    let addr = listener.local_addr().unwrap();
    NetworkTarget { host: addr.ip().to_string(), port: addr.port() }
}

/// A loopback target **nobody** listens on: a printer that is off. Port 1 is privileged and closed
/// on any development or CI machine.
pub(crate) fn unreachable_target() -> NetworkTarget {
    NetworkTarget {
        host: "127.0.0.1".into(),
        port: 1,
    }
}

/// A Zywell network module on loopback: it answers every `ZY0001FIND` with `reply`, from its own
/// address, as the real one does.
pub(crate) async fn zywell_module_answering(reply: Vec<u8>) -> std::net::SocketAddr {
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = socket.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 64];
        while let Ok((len, from)) = socket.recv_from(&mut buf).await {
            if &buf[..len] == b"ZY0001FIND" {
                let _ = socket.send_to(&reply, from).await;
            }
        }
    });
    address
}
