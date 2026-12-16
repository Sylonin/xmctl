//! Framing: `>` escape(kind, seq, length as u32 big-endian, payload, checksum) `<`.
//!
//! The checksum is the wrapping byte sum of everything from `kind` to the end of the payload.
//! `>`, `<` and `=` inside a frame are sent as `=` followed by the byte with bit 4 cleared.

const START: u8 = 0x3E;
const END: u8 = 0x3C;
const ESCAPE: u8 = 0x3D;
const ESCAPE_BIT: u8 = 0x10;

/// A frame larger than this is garbage; the buds' largest replies are a few hundred bytes.
const MAX_FRAME: usize = 4096;

/// The frame's message kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ack,
    /// Table 1 (`DATA_MDR`), every setting xmctl uses.
    Table1,
    /// Table 2 (`DATA_MDR_NO2`), pairing and multipoint.
    Table2,
    Other(u8),
}

impl Kind {
    #[must_use]
    pub fn byte(self) -> u8 {
        match self {
            Self::Ack => 0x01,
            Self::Table1 => 0x0C,
            Self::Table2 => 0x0E,
            Self::Other(b) => b,
        }
    }

    #[must_use]
    pub fn from_byte(b: u8) -> Self {
        match b {
            0x01 => Self::Ack,
            0x0C => Self::Table1,
            0x0E => Self::Table2,
            other => Self::Other(other),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: Kind,
    pub seq: u8,
    pub payload: Vec<u8>,
}

impl Frame {
    /// The ACK that answers this frame. It carries the other sequence number.
    #[must_use]
    pub fn ack(&self) -> Vec<u8> {
        encode(Kind::Ack, 1 - (self.seq & 1), &[])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    BadEscape,
    TooShort,
    TooLong,
    BadChecksum,
    BadLength,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BadEscape => "bad escape sequence",
            Self::TooShort => "frame too short",
            Self::TooLong => "frame too long",
            Self::BadChecksum => "bad checksum",
            Self::BadLength => "length field does not match the payload",
        })
    }
}

impl std::error::Error for FrameError {}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, b| sum.wrapping_add(*b))
}

fn push_escaped(out: &mut Vec<u8>, b: u8) {
    if matches!(b, START | END | ESCAPE) {
        out.extend([ESCAPE, b & !ESCAPE_BIT]);
    } else {
        out.push(b);
    }
}

/// One frame, ready to write.
///
/// # Panics
/// If `payload` exceeds `u32::MAX` bytes, which no request comes near.
#[must_use]
pub fn encode(kind: Kind, seq: u8, payload: &[u8]) -> Vec<u8> {
    let len = u32::try_from(payload.len()).expect("payload length fits in u32");
    let mut out = Vec::with_capacity(payload.len() + 12);
    out.push(START);
    let mut sum = 0u8;
    for b in [kind.byte(), seq]
        .into_iter()
        .chain(len.to_be_bytes())
        .chain(payload.iter().copied())
    {
        sum = sum.wrapping_add(b);
        push_escaped(&mut out, b);
    }
    push_escaped(&mut out, sum);
    out.push(END);
    out
}

/// Splits the byte stream from the buds into frames. Markers never occur inside a frame, so the
/// first `<` after a `>` ends it; bytes before a `>` are dropped.
#[derive(Debug, Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next buffered frame, `None` until a whole one has arrived.
    pub fn next_frame(&mut self) -> Option<Result<Frame, FrameError>> {
        let Some(start) = self.buf.iter().position(|&b| b == START) else {
            self.buf.clear();
            return None;
        };
        self.buf.drain(..start);
        let Some(end) = self.buf.iter().position(|&b| b == END) else {
            if self.buf.len() > MAX_FRAME {
                self.buf.clear();
                return Some(Err(FrameError::TooLong));
            }
            return None;
        };
        let decoded = decode(&self.buf[1..end]);
        self.buf.drain(..=end);
        Some(decoded)
    }
}

/// Decode the escaped bytes between the markers.
fn decode(escaped: &[u8]) -> Result<Frame, FrameError> {
    let mut raw = Vec::with_capacity(escaped.len());
    let mut bytes = escaped.iter();
    while let Some(&b) = bytes.next() {
        if b == ESCAPE {
            let &next = bytes.next().ok_or(FrameError::BadEscape)?;
            let unescaped = next | ESCAPE_BIT;
            if !matches!(unescaped, START | END | ESCAPE) {
                return Err(FrameError::BadEscape);
            }
            raw.push(unescaped);
        } else {
            raw.push(b);
        }
    }
    let [kind, seq, l0, l1, l2, l3, ..] = raw[..] else {
        return Err(FrameError::TooShort);
    };
    let (body, sum) = raw.split_at(raw.len() - 1);
    if body.len() < 6 {
        return Err(FrameError::TooShort);
    }
    if checksum(body) != sum[0] {
        return Err(FrameError::BadChecksum);
    }
    let payload = &body[6..];
    if u32::from_be_bytes([l0, l1, l2, l3]) as usize != payload.len() {
        return Err(FrameError::BadLength);
    }
    Ok(Frame {
        kind: Kind::from_byte(kind),
        seq,
        payload: payload.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_the_protocol_info_request() {
        assert_eq!(
            encode(Kind::Table1, 0, &[0x00, 0x00]),
            [
                0x3E, 0x0C, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x0E, 0x3C
            ]
        );
    }

    #[test]
    fn escapes_markers_and_round_trips() {
        let payload = [0x3C, 0x3D, 0x3E, 0x00, 0xFF];
        let wire = encode(Kind::Table1, 1, &payload);
        assert!(!wire[1..wire.len() - 1].contains(&START));
        assert!(!wire[1..wire.len() - 1].contains(&END));
        let mut d = Decoder::new();
        d.push(&wire);
        let f = d.next_frame().unwrap().unwrap();
        assert_eq!(
            (f.kind, f.seq, f.payload.as_slice()),
            (Kind::Table1, 1, &payload[..])
        );
    }

    #[test]
    fn escapes_a_checksum_that_equals_a_marker() {
        // 0x0C + 0x01 + 0x01 + 0x2F = 0x3D, the escape byte itself.
        let wire = encode(Kind::Table1, 1, &[0x2F]);
        let mut d = Decoder::new();
        d.push(&wire);
        assert_eq!(d.next_frame().unwrap().unwrap().payload, [0x2F]);
    }

    #[test]
    fn splits_a_stream_and_skips_noise() {
        let a = encode(Kind::Table1, 0, &[1, 2]);
        let b = encode(Kind::Ack, 1, &[]);
        let mut d = Decoder::new();
        d.push(&[0xAA, 0xBB]);
        d.push(&a[..4]);
        assert!(d.next_frame().is_none());
        d.push(&a[4..]);
        d.push(&b);
        assert_eq!(d.next_frame().unwrap().unwrap().payload, [1, 2]);
        assert_eq!(d.next_frame().unwrap().unwrap().kind, Kind::Ack);
        assert!(d.next_frame().is_none());
    }

    #[test]
    fn rejects_a_bad_checksum() {
        let mut wire = encode(Kind::Ack, 1, &[]);
        let n = wire.len();
        wire[n - 2] ^= 1;
        let mut d = Decoder::new();
        d.push(&wire);
        assert_eq!(d.next_frame(), Some(Err(FrameError::BadChecksum)));
    }

    #[test]
    fn ack_flips_the_sequence_number() {
        for (seq, want) in [(0, 1), (1, 0)] {
            let frame = Frame {
                kind: Kind::Table1,
                seq,
                payload: vec![],
            };
            let mut d = Decoder::new();
            d.push(&frame.ack());
            assert_eq!(d.next_frame().unwrap().unwrap().seq, want);
        }
    }
}
