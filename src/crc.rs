//! CRC-16/X-25, the checksum SML uses for both the transport frame and each message.
//!
//! Parameters: polynomial 0x1021 (reflected 0x8408), initial value 0xFFFF, input and
//! output reflected, final XOR 0xFFFF. The standard check value over `"123456789"` is
//! `0x906E`.
//!
//! **Byte order on the wire.** This crate assumes the CRC is transmitted low byte first,
//! as in HDLC, both in the transport end sequence and in a message's `Unsigned16` CRC
//! field. That assumption is decision D-003 and is the first thing the real-meter
//! corpus has to confirm. [`CrcCheck::Lenient`] accepts either order for meters that
//! disagree.

/// How strictly a CRC is checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CrcCheck {
    /// The CRC must match, low byte first on the wire. The default.
    #[default]
    Strict,
    /// The CRC must match in either byte order.
    Lenient,
    /// The CRC is not checked. For captures known to be damaged, never for billing.
    Off,
}

impl CrcCheck {
    /// Whether a CRC read from the wire as a big-endian `u16` matches the computed one.
    pub(crate) fn accepts(self, computed: u16, wire_be: u16) -> bool {
        match self {
            Self::Strict => wire_be == computed.swap_bytes(),
            Self::Lenient => wire_be == computed.swap_bytes() || wire_be == computed,
            Self::Off => true,
        }
    }
}

// A const fn cannot use `get_mut`, and both loops are bounded by the array length.
#[allow(clippy::indexing_slicing, clippy::cast_possible_truncation)]
const fn table() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u16;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0x8408 } else { crc >> 1 };
            bit += 1;
        }
        t[i] = crc;
        i += 1;
    }
    t
}

static TABLE: [u16; 256] = table();

/// An incremental CRC-16/X-25.
#[derive(Clone, Copy, Debug)]
pub struct Crc16(u16);

impl Default for Crc16 {
    fn default() -> Self {
        Self::new()
    }
}

impl Crc16 {
    /// A fresh CRC.
    pub const fn new() -> Self {
        Self(0xFFFF)
    }

    /// Add bytes.
    pub fn update(&mut self, bytes: &[u8]) {
        for &b in bytes {
            let [low, _] = (self.0 ^ u16::from(b)).to_le_bytes();
            // A `u8` index is always inside the 256-entry table.
            let entry = TABLE.get(usize::from(low)).copied().unwrap_or(0);
            self.0 = (self.0 >> 8) ^ entry;
        }
    }

    /// The CRC of everything added so far.
    pub const fn finish(self) -> u16 {
        self.0 ^ 0xFFFF
    }
}

/// The CRC-16/X-25 of `bytes`.
pub fn crc16(bytes: &[u8]) -> u16 {
    let mut c = Crc16::new();
    c.update(bytes);
    c.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_check_value() {
        assert_eq!(crc16(b"123456789"), 0x906E);
    }

    #[test]
    fn incremental_equals_one_shot() {
        let mut c = Crc16::new();
        c.update(b"1234");
        c.update(b"56789");
        assert_eq!(c.finish(), crc16(b"123456789"));
    }

    #[test]
    fn strict_wants_low_byte_first() {
        let crc = 0x906E;
        assert!(CrcCheck::Strict.accepts(crc, 0x6E90));
        assert!(!CrcCheck::Strict.accepts(crc, 0x906E));
        assert!(CrcCheck::Lenient.accepts(crc, 0x906E));
        assert!(CrcCheck::Off.accepts(crc, 0));
    }
}
