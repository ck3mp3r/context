//! The `/ws` stub: the handshake, the frames, and the accept-token helpers.

use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::fixture::{READY_TIMEOUT, WS_PATH};

/// The page's websocket: the socket it holds now, and how many have arrived.
///
/// The static server owns this state and answers `/dev/ws` on its own listener, so the app and the
/// stub share one ephemeral port. The debug bundle derives its URL from the page's location, which
/// is why no port is pinned.
#[derive(Clone)]
pub(crate) struct WebSocketSlot {
    client: Arc<Mutex<Option<TcpStream>>>,
    accepted: Arc<AtomicUsize>,
}

impl WebSocketSlot {
    pub(crate) fn new() -> Self {
        Self {
            client: Arc::new(Mutex::new(None)),
            accepted: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Answers one opening handshake and keeps the socket, replacing the one before it.
    ///
    /// A request without the handshake key is no upgrade, so its socket is dropped.
    pub(crate) fn accept(&self, stream: TcpStream, key: Option<&str>) {
        let Some(key) = key else {
            return;
        };
        let Some(stream) = ws_handshake(stream, key) else {
            return;
        };
        if let Ok(mut slot) = self.client.lock() {
            *slot = Some(stream);
        }
        self.accepted.fetch_add(1, Ordering::Relaxed);
    }
}

/// The test's handle on the served page's websocket, on the same loopback port as the app.
///
/// One accepted client is kept, so the test can send a text frame into the running SPA; a reload's
/// socket replaces the one before it.
pub(crate) struct WebSocketStub {
    pub(crate) addr: SocketAddr,
    pub(crate) slot: WebSocketSlot,
}

impl WebSocketStub {
    /// How many sockets the stub accepted, so a reload's own socket is the one that follows it.
    pub(crate) fn connections(&self) -> usize {
        self.slot.accepted.load(Ordering::Relaxed)
    }

    /// Waits until a socket after `previous` arrives, which is the page's own connection.
    pub(crate) fn wait_for_connection_after(&self, previous: usize) {
        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            let accepted = self.connections();
            if accepted > previous {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the app never opened ws://{}{WS_PATH} (accepted {accepted} sockets)",
                self.addr
            );
            thread::sleep(Duration::from_millis(25));
        }
    }

    /// Writes one text frame to the latest accepted socket.
    pub(crate) fn send(&self, text: &str) {
        if let Err(error) = self.write_frame(text) {
            panic!("the stub could not write a frame to the app's websocket: {error}");
        }
    }

    /// Writes one text frame, reporting a socket the page has closed instead of panicking.
    ///
    /// A resend outlives the socket it first wrote into: the write of a frame nobody reads fails
    /// once the peer's reset arrives, and the accept path puts the page's next socket in the slot,
    /// so the following attempt lands in the live one.
    pub(crate) fn write_frame(&self, text: &str) -> std::io::Result<()> {
        let mut slot = self
            .slot
            .client
            .lock()
            .expect("the stub's client slot should not be poisoned");
        let stream = slot
            .as_mut()
            .unwrap_or_else(|| panic!("the stub has no open websocket to carry {text:?}"));
        stream.write_all(&text_frame(text))?;
        let _ = stream.flush();
        Ok(())
    }
}

/// Answers the RFC 6455 opening handshake and keeps the socket for a later frame.
pub(crate) fn ws_handshake(mut stream: TcpStream, key: &str) -> Option<TcpStream> {
    if stream.set_nonblocking(false).is_err() {
        return None;
    }

    let head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        websocket_accept(key)
    );
    if stream.write_all(head.as_bytes()).is_err() {
        return None;
    }
    let _ = stream.flush();

    Some(stream)
}

/// One final text frame in the server-to-client direction, which RFC 6455 leaves unmasked.
pub(crate) fn text_frame(text: &str) -> Vec<u8> {
    let payload = text.as_bytes();
    let mut frame = Vec::with_capacity(payload.len() + 4);
    frame.push(0x81);
    if payload.len() < 126 {
        frame.push(payload.len() as u8);
    } else {
        assert!(
            payload.len() <= usize::from(u16::MAX),
            "one stub frame carries at most 64 KiB"
        );
        frame.push(126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    frame
}

/// The RFC 6455 accept token: `base64(SHA1(key + GUID))`.
pub(crate) fn websocket_accept(key: &str) -> String {
    let mut material = key.to_string();
    material.push_str("258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64(&sha1(material.as_bytes()))
}

/// SHA-1 of `bytes`, which is the hash the accept token covers.
pub(crate) fn sha1(bytes: &[u8]) -> [u8; 20] {
    let mut digest: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];

    let bit_len = (bytes.len() as u64) * 8;
    let mut message = bytes.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in message.as_chunks::<64>().0 {
        let mut words = [0u32; 80];
        for (index, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            words[index] = u32::from_be_bytes(*word);
        }
        for index in 16..80 {
            words[index] =
                (words[index - 3] ^ words[index - 8] ^ words[index - 14] ^ words[index - 16])
                    .rotate_left(1);
        }

        let [mut a, mut b, mut c, mut d, mut e] = digest;
        for (index, word) in words.iter().enumerate() {
            let (f, k) = match index {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        digest[0] = digest[0].wrapping_add(a);
        digest[1] = digest[1].wrapping_add(b);
        digest[2] = digest[2].wrapping_add(c);
        digest[3] = digest[3].wrapping_add(d);
        digest[4] = digest[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (index, word) in digest.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Standard base64 with padding, the alphabet the accept token uses.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = (u32::from(chunk[0]) << 16)
            | (u32::from(chunk.get(1).copied().unwrap_or(0)) << 8)
            | u32::from(chunk.get(2).copied().unwrap_or(0));
        encoded.push(char::from(ALPHABET[((triple >> 18) & 0x3f) as usize]));
        encoded.push(char::from(ALPHABET[((triple >> 12) & 0x3f) as usize]));
        encoded.push(match chunk.len() {
            1 => '=',
            _ => char::from(ALPHABET[((triple >> 6) & 0x3f) as usize]),
        });
        encoded.push(match chunk.len() {
            1 | 2 => '=',
            _ => char::from(ALPHABET[(triple & 0x3f) as usize]),
        });
    }
    encoded
}

/// RFC 6455 section 1.3 is the one published accept-token vector, so it pins the handshake helpers.
#[test]
fn websocket_accept_matches_the_rfc_example() {
    assert_eq!(
        websocket_accept("dGhlIHNhbXBsZSBub25jZQ=="),
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    );
}
