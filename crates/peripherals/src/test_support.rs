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

/// A fake Zywell module on loopback and what it received.
pub(crate) struct FakeModule {
    pub(crate) address: std::net::SocketAddr,
    saves: std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    questions: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl FakeModule {
    /// The `ZY0001SAVE`s it took.
    pub(crate) fn saves(&self) -> Vec<Vec<u8>> {
        self.saves.lock().unwrap().clone()
    }

    /// How many times it was asked `ZY0001FIND`.
    pub(crate) fn questions(&self) -> usize {
        self.questions.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// How long a fake Zywell module goes on answering after a `ZY0001SAVE` before it restarts. The
/// real one answers for about 1.5 s with the new settings, still at its old address.
pub(crate) const MODULE_ANSWERS_BEFORE_RESTART: std::time::Duration =
    std::time::Duration::from_millis(150);

/// What a fake Zywell module does after a `ZY0001SAVE`.
pub(crate) struct AfterSave {
    /// How long it stays quiet while it restarts.
    pub(crate) restart: std::time::Duration,
    /// What it answers once restarted; `None`, never again (a printer the router gives no address
    /// to).
    pub(crate) answer: Option<Vec<u8>>,
    /// Whether the first question after the save is lost on the way, as a datagram can be.
    pub(crate) loses_first_question: bool,
}

/// The headers a fake Ethernet module speaks: its question, its answer and its save.
pub(crate) struct ModuleHeaders {
    pub(crate) find: &'static [u8],
    pub(crate) found: &'static [u8],
    pub(crate) save: &'static [u8],
}

pub(crate) const ZYWELL_HEADERS: ModuleHeaders =
    ModuleHeaders { find: b"ZY0001FIND", found: b"ZY0001FOUND", save: b"ZY0001SAVE" };

pub(crate) const XPRINTER_HEADERS: ModuleHeaders =
    ModuleHeaders { find: b"XP0001FIND", found: b"XP0001FOUND", save: b"XP0001SAVE" };

/// A Zywell network module on loopback that takes a `ZY0001SAVE` as the real one does: it records
/// it, answers with the saved settings for [`MODULE_ANSWERS_BEFORE_RESTART`], goes quiet while it
/// restarts and then answers as `after_save` says.
pub(crate) async fn zywell_module_with_settings(
    reply: Vec<u8>,
    after_save: AfterSave,
) -> FakeModule {
    module_with_settings(ZYWELL_HEADERS, reply, after_save).await
}

/// A network module on loopback speaking `headers`, that takes a save as a Zywell module does: it
/// records it, answers with the saved settings for [`MODULE_ANSWERS_BEFORE_RESTART`], goes quiet
/// while it restarts and then answers as `after_save` says.
pub(crate) async fn module_with_settings(
    headers: ModuleHeaders,
    reply: Vec<u8>,
    after_save: AfterSave,
) -> FakeModule {
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let module = FakeModule {
        address: socket.local_addr().unwrap(),
        saves: std::sync::Arc::default(),
        questions: std::sync::Arc::default(),
    };
    let (recorded, asked) = (module.saves.clone(), module.questions.clone());
    tokio::spawn(async move {
        let mut saved: Option<(tokio::time::Instant, Vec<u8>)> = None;
        let mut questions_after_save = 0;
        let mut buf = [0u8; 128];
        while let Ok((len, from)) = socket.recv_from(&mut buf).await {
            let datagram = &buf[..len];
            if let Some(settings) = datagram.strip_prefix(headers.save) {
                recorded.lock().unwrap().push(datagram.to_vec());
                let mut answer = [headers.found, settings].concat();
                answer.truncate(64);
                saved = Some((tokio::time::Instant::now(), answer));
                continue;
            }
            if datagram != headers.find {
                continue;
            }
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if saved.is_some() {
                questions_after_save += 1;
                if questions_after_save == 1 && after_save.loses_first_question {
                    continue;
                }
            }
            let restarted = MODULE_ANSWERS_BEFORE_RESTART + after_save.restart;
            let answer = match &saved {
                None => Some(&reply),
                Some((at, answer)) if at.elapsed() < MODULE_ANSWERS_BEFORE_RESTART => Some(answer),
                Some((at, _)) if at.elapsed() < restarted => None,
                Some(_) => after_save.answer.as_ref(),
            };
            if let Some(answer) = answer {
                let _ = socket.send_to(answer, from).await;
            }
        }
    });
    module
}

/// A Zywell network module on loopback: it answers every `ZY0001FIND` with `reply`, from its own
/// address, as the real one does.
pub(crate) async fn zywell_module_answering(reply: Vec<u8>) -> std::net::SocketAddr {
    module_answering(ZYWELL_HEADERS, reply).await
}

/// A network module on loopback speaking `headers`: it answers every question with `reply`, from
/// its own address.
pub(crate) async fn module_answering(headers: ModuleHeaders, reply: Vec<u8>) -> std::net::SocketAddr {
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = socket.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 64];
        while let Ok((len, from)) = socket.recv_from(&mut buf).await {
            if &buf[..len] == headers.find {
                let _ = socket.send_to(&reply, from).await;
            }
        }
    });
    address
}

/// The answer of an Iggual 80 mm printer (module `ZY80-Q1`), captured on a shop network: MAC
/// `00:52:2C:AA:32:C5` (the one ARP gives for it), then its address 192.168.100.174, mask,
/// gateway, port 9100, address from the router (DHCP) and model.
pub(crate) const IGGUAL_REPLY: [u8; 64] = [
    0x5a, 0x59, 0x30, 0x30, 0x30, 0x31, 0x46, 0x4f, 0x55, 0x4e, 0x44, 0x00, 0x52, 0x2c, 0xaa,
    0x32, 0xc5, 0x3c, 0x00, 0xc0, 0xa8, 0x64, 0xae, 0xff, 0xff, 0xff, 0x00, 0xc0, 0xa8, 0x64,
    0x01, 0x8c, 0x23, 0x01, 0x5a, 0x59, 0x38, 0x30, 0x2d, 0x51, 0x31, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
    0x13, 0x00, 0x00, 0x00,
];

/// The same printer at its factory settings, captured from another network: fixed address
/// 192.168.1.100, mask, gateway 192.168.1.1, port 9100 and DHCP off.
pub(crate) const FACTORY_REPLY: &str = "5a5930303031464f554e4400522caa32c53c00c0a80164ff\
                                        ffff00c0a801018c23005a5938302d513100000000000000\
                                        00000000000000000000000113000000";

/// The MAC of that printer.
pub(crate) const IGGUAL_MAC: &str = "00:52:2C:AA:32:C5";

/// An Xprinter's answer at its factory address 192.168.123.100, laid out as the maker's SDK reads
/// one (`UdpDevice`): MAC, two bytes, address, mask, gateway, port 9100 and DHCP off. Not captured
/// from a printer.
pub(crate) const XPRINTER_FACTORY_REPLY: &str = "585030303031464f554e44dc0d301122332200c0a87b64\
                                                 ffffff00c0a87b018c2300";

/// The MAC in that answer.
pub(crate) const XPRINTER_MAC: &str = "DC:0D:30:11:22:33";

/// A Hi-Flying WiFi module on loopback, and how many times it was greeted.
pub(crate) struct FakeWifiModule {
    pub(crate) address: std::net::SocketAddr,
    greetings: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl FakeWifiModule {
    /// How many `HF-A11ASSISTHREAD` it took.
    pub(crate) fn greetings(&self) -> usize {
        self.greetings.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// A Hi-Flying WiFi module on loopback that answers every `HF-A11ASSISTHREAD` with `answer` once
/// `joins_after` has passed, the way a printer appears on the shop's WiFi a while after its
/// restart. It answers from its own address, as the real one does.
pub(crate) async fn hiflying_module(answer: &str, joins_after: std::time::Duration) -> FakeWifiModule {
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let module = FakeWifiModule {
        address: socket.local_addr().unwrap(),
        greetings: std::sync::Arc::default(),
    };
    let (greeted, answer) = (module.greetings.clone(), answer.to_owned());
    let joined_at = tokio::time::Instant::now() + joins_after;
    tokio::spawn(async move {
        let mut buf = [0u8; 64];
        while let Ok((len, from)) = socket.recv_from(&mut buf).await {
            if &buf[..len] != b"HF-A11ASSISTHREAD" {
                continue;
            }
            greeted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if tokio::time::Instant::now() >= joined_at {
                let _ = socket.send_to(answer.as_bytes(), from).await;
            }
        }
    });
    module
}

/// The answer of the Iggual TP EASY 80 WiFi (module `WF-B30D`) on a shop's WiFi, as seen on the
/// bench: its address, its MAC without separators and its model.
pub(crate) const WIFI_MODULE_ANSWER: &str = "192.168.100.37,A4B039F38318,WF-B30D";

/// The MAC of that printer, as the registry keys it.
pub(crate) const WIFI_PRINTER_MAC: &str = "A4:B0:39:F3:83:18";

/// The bytes a hex capture stands for.
pub(crate) fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

/// A registry on a temp path of its own: a test must never touch the machine's real
/// `devices.json`.
pub(crate) fn temp_registry(name: &str) -> crate::registry::DeviceRegistry {
    let dir = std::env::temp_dir().join(format!(
        "erplora-peripherals-test-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    crate::registry::DeviceRegistry::load(dir.join("devices.json"))
}
