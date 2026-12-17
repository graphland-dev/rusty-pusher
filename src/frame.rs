//! Server side of the RFC 6455 framing layer.
//!
//! Frames sent by a server are not masked, so the encoded bytes are the same for every recipient.
//! A broadcast is therefore encoded once and shared by reference count across all subscribers.

use bytes::{BufMut, Bytes, BytesMut};

const CONTINUATION: u8 = 0x0;
const TEXT: u8 = 0x1;
const BINARY: u8 = 0x2;
const CLOSE: u8 = 0x8;
const PING: u8 = 0x9;
const PONG: u8 = 0xA;

pub const CLOSE_PROTOCOL_ERROR: u16 = 1002;
pub const CLOSE_INVALID_DATA: u16 = 1007;
pub const CLOSE_TOO_BIG: u16 = 1009;

fn encode(opcode: u8, payload: &[u8]) -> Bytes {
    let mut buf = BytesMut::with_capacity(payload.len() + 10);
    buf.put_u8(0x80 | opcode);
    match payload.len() {
        len @ 0..=125 => buf.put_u8(len as u8),
        len @ 126..=0xFFFF => {
            buf.put_u8(126);
            buf.put_u16(len as u16);
        }
        len => {
            buf.put_u8(127);
            buf.put_u64(len as u64);
        }
    }
    buf.put_slice(payload);
    buf.freeze()
}

pub fn text(payload: &str) -> Bytes {
    encode(TEXT, payload.as_bytes())
}

pub fn ping() -> Bytes {
    encode(PING, &[])
}

pub fn pong(payload: &[u8]) -> Bytes {
    encode(PONG, payload)
}

pub fn close(code: Option<u16>) -> Bytes {
    match code {
        Some(code) => encode(CLOSE, &code.to_be_bytes()),
        None => encode(CLOSE, &[]),
    }
}

/// Whether an encoded frame carries a message, rather than being a ping, pong or close.
pub fn is_message(frame: &[u8]) -> bool {
    frame.first().is_some_and(|first| first & 0x0F < CLOSE)
}

#[derive(Debug, PartialEq)]
pub enum Message {
    /// A complete, unmasked text or binary message. Text is validated as UTF-8.
    Data(BytesMut),
    Ping(BytesMut),
    Pong,
    Close(Option<u16>),
}

/// Incremental decoder. `next` can be called again whenever more bytes were appended.
pub struct Decoder {
    max_len: usize,
    partial: Option<(u8, BytesMut)>,
}

impl Decoder {
    pub fn new(max_len: usize) -> Self {
        Self { max_len, partial: None }
    }

    /// Returns `Ok(None)` when more bytes are needed and `Err(close_code)` on a violation.
    pub fn next(&mut self, buf: &mut BytesMut) -> Result<Option<Message>, u16> {
        loop {
            let Some((fin, opcode, payload)) = self.next_frame(buf)? else {
                return Ok(None);
            };

            match opcode {
                PING => return Ok(Some(Message::Ping(payload))),
                PONG => return Ok(Some(Message::Pong)),
                CLOSE => return Self::parse_close(&payload).map(|c| Some(Message::Close(c))),
                TEXT | BINARY => {
                    if self.partial.is_some() {
                        return Err(CLOSE_PROTOCOL_ERROR);
                    }
                    if fin {
                        return Self::finish(opcode, payload).map(Some);
                    }
                    self.partial = Some((opcode, payload));
                }
                CONTINUATION => {
                    let Some((opcode, mut message)) = self.partial.take() else {
                        return Err(CLOSE_PROTOCOL_ERROR);
                    };
                    message.extend_from_slice(&payload);
                    if fin {
                        return Self::finish(opcode, message).map(Some);
                    }
                    self.partial = Some((opcode, message));
                }
                _ => return Err(CLOSE_PROTOCOL_ERROR),
            }
        }
    }

    fn next_frame(&self, buf: &mut BytesMut) -> Result<Option<(bool, u8, BytesMut)>, u16> {
        let [first, second, ..] = buf[..] else { return Ok(None) };
        let fin = first & 0x80 != 0;
        let opcode = first & 0x0F;

        // No extension is ever negotiated, and clients must mask everything they send.
        if first & 0x70 != 0 || second & 0x80 == 0 {
            return Err(CLOSE_PROTOCOL_ERROR);
        }

        let short_len = second & 0x7F;
        if opcode >= CLOSE && (!fin || short_len > 125) {
            return Err(CLOSE_PROTOCOL_ERROR);
        }

        let (len, mask_at) = match short_len {
            126 => {
                let Some(b) = buf.get(2..4) else { return Ok(None) };
                (u16::from_be_bytes(b.try_into().unwrap()) as u64, 4)
            }
            127 => {
                let Some(b) = buf.get(2..10) else { return Ok(None) };
                (u64::from_be_bytes(b.try_into().unwrap()), 10)
            }
            len => (len as u64, 2),
        };

        let buffered = self.partial.as_ref().map_or(0, |(_, p)| p.len());
        if opcode < CLOSE && len > (self.max_len - buffered.min(self.max_len)) as u64 {
            return Err(CLOSE_TOO_BIG);
        }

        let len = len as usize;
        let start = mask_at + 4;
        if buf.len() < start + len {
            return Ok(None);
        }

        let mut frame = buf.split_to(start + len);
        let mask: [u8; 4] = frame[mask_at..start].try_into().unwrap();
        let mut payload = frame.split_off(start);
        unmask(&mut payload, mask);
        Ok(Some((fin, opcode, payload)))
    }

    fn finish(opcode: u8, payload: BytesMut) -> Result<Message, u16> {
        if opcode == TEXT && std::str::from_utf8(&payload).is_err() {
            return Err(CLOSE_INVALID_DATA);
        }
        Ok(Message::Data(payload))
    }

    fn parse_close(payload: &[u8]) -> Result<Option<u16>, u16> {
        match payload {
            [] => Ok(None),
            [_] => Err(CLOSE_PROTOCOL_ERROR),
            [a, b, reason @ ..] => {
                let code = u16::from_be_bytes([*a, *b]);
                let allowed = matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999);
                if !allowed || std::str::from_utf8(reason).is_err() {
                    return Err(CLOSE_PROTOCOL_ERROR);
                }
                Ok(Some(code))
            }
        }
    }
}

fn unmask(data: &mut [u8], mask: [u8; 4]) {
    let wide = u64::from_ne_bytes([
        mask[0], mask[1], mask[2], mask[3], mask[0], mask[1], mask[2], mask[3],
    ]);
    let mut chunks = data.chunks_exact_mut(8);
    for chunk in &mut chunks {
        let word = u64::from_ne_bytes((&*chunk).try_into().unwrap()) ^ wide;
        chunk.copy_from_slice(&word.to_ne_bytes());
    }
    for (i, b) in chunks.into_remainder().iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client_frame(fin: bool, opcode: u8, payload: &[u8]) -> Vec<u8> {
        let mask = [0x12, 0x34, 0x56, 0x78];
        let mut out = vec![if fin { 0x80 } else { 0 } | opcode];
        match payload.len() {
            n @ 0..=125 => out.push(0x80 | n as u8),
            n @ 126..=0xFFFF => {
                out.push(0x80 | 126);
                out.extend((n as u16).to_be_bytes());
            }
            n => {
                out.push(0x80 | 127);
                out.extend((n as u64).to_be_bytes());
            }
        }
        out.extend(mask);
        out.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        out
    }

    fn data(s: &[u8]) -> Option<Message> {
        Some(Message::Data(BytesMut::from(s)))
    }

    #[test]
    fn decodes_every_length_class_byte_by_byte() {
        for len in [0, 1, 7, 8, 9, 125, 126, 127, 65535, 65536] {
            let payload = vec![b'x'; len];
            let wire = client_frame(true, TEXT, &payload);
            let mut dec = Decoder::new(1 << 20);
            let mut buf = BytesMut::new();
            // Feeding the first 20 and last bytes singly covers every header split point.
            for b in &wire[..wire.len().min(20)] {
                assert_eq!(dec.next(&mut buf), Ok(None));
                buf.put_u8(*b);
            }
            buf.extend_from_slice(&wire[wire.len().min(20)..]);
            assert_eq!(dec.next(&mut buf), Ok(data(&payload)), "len {len}");
            assert!(buf.is_empty());
        }
    }

    #[test]
    fn reassembles_fragments_around_control_frames() {
        let mut buf = BytesMut::new();
        // "é" is split across two fragments, so UTF-8 must be checked on the whole message.
        buf.extend(client_frame(false, TEXT, b"h\xC3"));
        buf.extend(client_frame(true, PING, b"p"));
        buf.extend(client_frame(true, CONTINUATION, b"\xA9"));
        let mut dec = Decoder::new(100);
        assert_eq!(dec.next(&mut buf), Ok(Some(Message::Ping(BytesMut::from(&b"p"[..])))));
        assert_eq!(dec.next(&mut buf), Ok(data("hé".as_bytes())));
        assert_eq!(dec.next(&mut buf), Ok(None));
    }

    #[test]
    fn rejects_violations() {
        let check = |bytes: Vec<u8>, code| {
            let mut buf = BytesMut::from(&bytes[..]);
            assert_eq!(Decoder::new(100).next(&mut buf), Err(code), "{bytes:x?}");
        };
        check(vec![0x81, 0x01, b'a'], CLOSE_PROTOCOL_ERROR); // unmasked
        check(vec![0xC1, 0x80], CLOSE_PROTOCOL_ERROR); // reserved bit
        check(vec![0x83, 0x80, 0, 0, 0, 0], CLOSE_PROTOCOL_ERROR); // unknown opcode
        check(vec![0x09, 0x80], CLOSE_PROTOCOL_ERROR); // fragmented control frame
        check(client_frame(true, CONTINUATION, b"a"), CLOSE_PROTOCOL_ERROR);
        check(client_frame(true, TEXT, b"\xFF"), CLOSE_INVALID_DATA);
        check(client_frame(true, TEXT, &[b'a'; 101]), CLOSE_TOO_BIG);
        check(client_frame(true, CLOSE, &[3]), CLOSE_PROTOCOL_ERROR);
        check(client_frame(true, CLOSE, &1005u16.to_be_bytes()), CLOSE_PROTOCOL_ERROR);
        let huge = [&[0x81, 0xFF][..], &u64::MAX.to_be_bytes()].concat();
        check(huge, CLOSE_TOO_BIG);
        // The limit applies to the reassembled message, not to each fragment.
        let parts = [client_frame(false, TEXT, &[b'a'; 60]), client_frame(true, CONTINUATION, &[b'a'; 60])];
        check(parts.concat(), CLOSE_TOO_BIG);
    }

    #[test]
    fn encodes_headers() {
        assert_eq!(text("hi")[..], *b"\x81\x02hi");
        assert_eq!(text(&"a".repeat(126))[..4], [0x81, 126, 0, 126]);
        assert_eq!(text(&"a".repeat(65536))[..10], [0x81, 127, 0, 0, 0, 0, 0, 1, 0, 0]);
        assert_eq!(close(Some(4001))[..], [0x88, 2, 0x0F, 0xA1]);
    }
}
