//! SML transport protocol version 1: framing, escaping, padding and the frame CRC.
//!
//! ```text
//! 1b 1b 1b 1b  01 01 01 01      start sequence
//! …payload…                     SML messages, padded with 0x00 to a multiple of 4
//! 1b 1b 1b 1b  1a pp cc cc      end sequence: pp padding bytes, cc cc CRC
//! ```
//!
//! After the start sequence the stream is read in 4-byte words. A word of four `0x1b`
//! is an escape: the next word is a command. `1b 1b 1b 1b` again means the payload
//! itself contains those four bytes; `1a …` ends the frame; `01 01 01 01` starts a new
//! one. Escapes are aligned to 4 bytes, which is why the payload is padded (decision
//! D-002, to be confirmed against real captures).
//!
//! The CRC covers every transmitted byte from the start sequence up to and including
//! the padding count.

use crate::crc::{Crc16, CrcCheck};
use crate::{Error, Result};

/// The escape word.
pub const ESCAPE: [u8; 4] = [0x1B; 4];
/// The start command of transport version 1.
pub const START: [u8; 4] = [0x01; 4];
/// The first byte of the end command.
pub const END: u8 = 0x1A;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Looking for the 8-byte start sequence; the number of bytes matched so far.
    Hunting(u8),
    /// Inside a frame, collecting a payload word.
    Payload,
    /// Inside a frame, collecting the word after an escape.
    Command,
}

/// A sans-I/O transport decoder over a caller-provided buffer.
///
/// Feed it bytes as they arrive, from an optical head, a serial line or a capture file,
/// and it hands out each complete, verified payload. It never allocates and never
/// panics. Garbage before a start sequence is skipped.
///
/// ```
/// use sml_kit::{Decoder, encode_frame};
///
/// let mut wire = [0u8; 64];
/// let n = encode_frame(&[0x01, 0x02, 0x03], &mut wire).unwrap();
///
/// let mut buf = [0u8; 64];
/// let mut decoder = Decoder::new(&mut buf);
/// let mut frames = 0;
/// decoder.push_slice(&wire[..n], |frame| {
///     assert_eq!(frame.unwrap(), &[0x01, 0x02, 0x03]);
///     frames += 1;
/// });
/// assert_eq!(frames, 1);
/// ```
#[derive(Debug)]
pub struct Decoder<'b> {
    buf: &'b mut [u8],
    len: usize,
    state: State,
    word: [u8; 4],
    word_len: usize,
    crc: Crc16,
    check: CrcCheck,
}

impl<'b> Decoder<'b> {
    /// A decoder that assembles frames in `buf`. A frame larger than `buf` is reported
    /// as [`Error::BufferFull`] and skipped.
    pub fn new(buf: &'b mut [u8]) -> Self {
        Self {
            buf,
            len: 0,
            state: State::Hunting(0),
            word: [0; 4],
            word_len: 0,
            crc: Crc16::new(),
            check: CrcCheck::Strict,
        }
    }

    /// Set how the frame CRC is checked. [`CrcCheck::Strict`] by default.
    #[must_use]
    pub fn with_crc_check(mut self, check: CrcCheck) -> Self {
        self.check = check;
        self
    }

    /// Feed every byte of `data`, calling `on_frame` for each complete frame or error.
    pub fn push_slice(&mut self, data: &[u8], mut on_frame: impl FnMut(Result<&[u8]>)) {
        for &b in data {
            match self.push(b) {
                Ok(Some(frame)) => on_frame(Ok(frame)),
                Ok(None) => {}
                Err(e) => on_frame(Err(e)),
            }
        }
    }

    /// Feed one byte. Returns the payload when this byte completes a frame.
    pub fn push(&mut self, byte: u8) -> Result<Option<&[u8]>> {
        match self.state {
            State::Hunting(matched) => {
                self.hunt(matched, byte);
                Ok(None)
            }
            State::Payload | State::Command => {
                if let Some(slot) = self.word.get_mut(self.word_len) {
                    *slot = byte;
                }
                self.word_len += 1;
                if self.word_len < 4 {
                    return Ok(None);
                }
                self.word_len = 0;
                let word = self.word;
                if self.state == State::Payload { self.payload_word(word) } else { self.command_word(word) }
            }
        }
    }

    fn hunt(&mut self, matched: u8, byte: u8) {
        let expected = if matched < 4 { 0x1B } else { 0x01 };
        let next = if byte == expected {
            matched + 1
        } else if byte == 0x1B {
            // A fifth 0x1b keeps the last four as a possible escape.
            if matched >= 4 { 4 } else { 1 }
        } else {
            0
        };
        if next == 8 {
            self.begin_frame();
        } else {
            self.state = State::Hunting(next);
        }
    }

    fn begin_frame(&mut self) {
        self.len = 0;
        self.word_len = 0;
        self.crc = Crc16::new();
        self.crc.update(&ESCAPE);
        self.crc.update(&START);
        self.state = State::Payload;
    }

    fn abort(&mut self, e: Error) -> Result<Option<&[u8]>> {
        self.state = State::Hunting(0);
        Err(e)
    }

    fn append(&mut self, word: [u8; 4]) -> Result<()> {
        let end = self.len.checked_add(4).ok_or(Error::BufferFull)?;
        self.buf.get_mut(self.len..end).ok_or(Error::BufferFull)?.copy_from_slice(&word);
        self.len = end;
        Ok(())
    }

    fn payload_word(&mut self, word: [u8; 4]) -> Result<Option<&[u8]>> {
        self.crc.update(&word);
        if word == ESCAPE {
            self.state = State::Command;
            return Ok(None);
        }
        match self.append(word) {
            Ok(()) => Ok(None),
            Err(e) => self.abort(e),
        }
    }

    fn command_word(&mut self, word: [u8; 4]) -> Result<Option<&[u8]>> {
        self.state = State::Payload;
        if word == ESCAPE {
            self.crc.update(&word);
            return match self.append(ESCAPE) {
                Ok(()) => Ok(None),
                Err(e) => self.abort(e),
            };
        }
        if word == START {
            self.begin_frame();
            return Err(Error::UnexpectedStart);
        }
        let [cmd, padding, hi, lo] = word;
        if cmd != END {
            return self.abort(Error::InvalidEscape(word));
        }
        self.crc.update(&[cmd, padding]);
        let computed = self.crc.finish();
        let found = u16::from_be_bytes([hi, lo]);
        self.state = State::Hunting(0);
        if !self.check.accepts(computed, found) {
            return Err(Error::FrameCrc { computed, found });
        }
        let padding = usize::from(padding);
        let Some(payload_len) = self.len.checked_sub(padding).filter(|_| padding <= 3) else {
            return Err(Error::InvalidPadding);
        };
        let payload = self.buf.get(..self.len).ok_or(Error::BufferFull)?;
        let (data, pad) = payload.split_at(payload_len);
        if pad.iter().any(|&b| b != 0) {
            return Err(Error::InvalidPadding);
        }
        Ok(Some(data))
    }
}

/// Frame `payload` for transport version 1 into `out`: start sequence, escaped payload,
/// zero padding to a multiple of 4, end sequence and CRC (low byte first). Returns the
/// number of bytes written.
pub fn encode_frame(payload: &[u8], out: &mut [u8]) -> Result<usize> {
    let mut w = crate::tl::Writer::new(out);
    w.raw(&ESCAPE)?;
    w.raw(&START)?;
    let mut chunks = payload.chunks(4);
    let mut padding = 0u8;
    for chunk in &mut chunks {
        let mut word = [0u8; 4];
        word.get_mut(..chunk.len()).ok_or(Error::OutputTooSmall)?.copy_from_slice(chunk);
        if chunk.len() < 4 {
            padding = u8::try_from(4 - chunk.len()).unwrap_or(0);
        }
        if word == ESCAPE {
            w.raw(&ESCAPE)?;
        }
        w.raw(&word)?;
    }
    w.raw(&ESCAPE)?;
    w.raw(&[END, padding])?;
    let crc = crate::crc::crc16(w.written());
    w.raw(&crc.to_le_bytes())?;
    Ok(w.position())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_all(wire: &[u8]) -> ([u8; 128], usize, usize) {
        let mut buf = [0u8; 128];
        let mut out = [0u8; 128];
        let mut out_len = 0;
        let mut frames = 0;
        let mut d = Decoder::new(&mut buf);
        d.push_slice(wire, |f| {
            let f = f.unwrap();
            out[..f.len()].copy_from_slice(f);
            out_len = f.len();
            frames += 1;
        });
        (out, out_len, frames)
    }

    #[test]
    fn round_trip_with_padding() {
        for len in 0..=9 {
            let payload: [u8; 9] = core::array::from_fn(|i| u8::try_from(i).unwrap() + 0x40);
            let mut wire = [0u8; 64];
            let n = encode_frame(&payload[..len], &mut wire).unwrap();
            assert_eq!(n % 4, 0);
            let (out, out_len, frames) = decode_all(&wire[..n]);
            assert_eq!(frames, 1);
            assert_eq!(&out[..out_len], &payload[..len]);
        }
    }

    #[test]
    fn escaped_payload_word_survives() {
        let payload = [0x76, 0x05, 0x00, 0x00, 0x1B, 0x1B, 0x1B, 0x1B, 0x62, 0x00];
        let mut wire = [0u8; 64];
        let n = encode_frame(&payload, &mut wire).unwrap();
        // The aligned 1b1b1b1b word is doubled on the wire.
        assert_eq!(&wire[12..20], &[0x1B; 8]);
        let (out, out_len, _) = decode_all(&wire[..n]);
        assert_eq!(&out[..out_len], &payload);
    }

    #[test]
    fn garbage_before_the_start_is_skipped() {
        let mut wire = [0u8; 64];
        wire[..5].copy_from_slice(&[0x00, 0x1B, 0x1B, 0x42, 0x1B]);
        let n = encode_frame(&[1, 2, 3, 4], &mut wire[5..]).unwrap();
        let (out, out_len, frames) = decode_all(&wire[..5 + n]);
        assert_eq!(frames, 1);
        assert_eq!(&out[..out_len], &[1, 2, 3, 4]);
    }

    #[test]
    fn a_flipped_bit_fails_the_crc() {
        let mut wire = [0u8; 64];
        let n = encode_frame(&[1, 2, 3, 4], &mut wire).unwrap();
        wire[9] ^= 0x01;
        let mut buf = [0u8; 64];
        let mut d = Decoder::new(&mut buf);
        let mut errors = 0;
        d.push_slice(&wire[..n], |f| {
            assert!(matches!(f, Err(Error::FrameCrc { .. })));
            errors += 1;
        });
        assert_eq!(errors, 1);
    }

    #[test]
    fn a_frame_larger_than_the_buffer_is_reported() {
        let mut wire = [0u8; 64];
        let n = encode_frame(&[7; 20], &mut wire).unwrap();
        let mut buf = [0u8; 8];
        let mut d = Decoder::new(&mut buf);
        let mut full = false;
        d.push_slice(&wire[..n], |f| full |= f == Err(Error::BufferFull));
        assert!(full);
    }
}
