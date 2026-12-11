//! What the printers' discovery protocols share on UDP: a socket that may broadcast, and waiting
//! for the first answer that reads as one.

use std::net::SocketAddr;

use tokio::net::UdpSocket;
use tokio::time::Instant;

pub(super) async fn broadcast_socket() -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    socket.set_broadcast(true)?;
    Ok(socket)
}

/// What `read` makes of the first datagram it takes among those reaching `socket` before
/// `deadline`, with where that datagram came from.
pub(super) async fn next_answer<T>(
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
    use std::time::Duration;

    use super::*;

    async fn loopback_pair() -> (UdpSocket, UdpSocket) {
        let listener = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sender = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        sender.connect(listener.local_addr().unwrap()).await.unwrap();
        (listener, sender)
    }

    #[tokio::test]
    async fn the_datagrams_read_refuses_are_skipped_until_one_it_takes() {
        let (listener, sender) = loopback_pair().await;
        sender.send(b"noise").await.unwrap();
        sender.send(b"answer").await.unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        let read = |datagram: &[u8]| (datagram == b"answer").then_some("taken");
        let answer = next_answer(&listener, deadline, read).await;

        assert_eq!(answer, Some(("taken", sender.local_addr().unwrap())));
    }

    #[tokio::test]
    async fn without_an_answer_the_wait_ends_at_its_deadline() {
        let (listener, _sender) = loopback_pair().await;
        let started = std::time::Instant::now();

        let deadline = Instant::now() + Duration::from_millis(100);
        let answer = next_answer(&listener, deadline, |datagram| Some(datagram.to_vec())).await;

        assert_eq!(answer, None);
        assert!(started.elapsed() < Duration::from_secs(2), "took {:?}", started.elapsed());
    }

    #[tokio::test]
    async fn a_socket_for_the_questions_may_broadcast() {
        let socket = broadcast_socket().await.unwrap();

        assert!(socket.broadcast().unwrap());
    }
}
