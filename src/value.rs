use core::fmt;

use crate::tl::{Kind, Reader};
use crate::{Error, Result};

/// The value of a list entry: `SML_Value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmlValue<'a> {
    /// A boolean.
    Bool(bool),
    /// A byte string: identifiers, text, signatures.
    Bytes(&'a [u8]),
    /// A signed integer.
    Int(i64),
    /// An unsigned integer.
    Uint(u64),
}

impl<'a> SmlValue<'a> {
    pub(crate) fn read(r: &mut Reader<'a>) -> Result<Self> {
        let mut peek = r.clone();
        let tl = peek.read_tl()?;
        match tl.kind {
            Kind::Boolean => r.boolean().map(Self::Bool),
            Kind::OctetString => r.octet_string().map(Self::Bytes),
            Kind::Integer => r.integer().map(Self::Int),
            Kind::Unsigned => r.unsigned().map(Self::Uint),
            Kind::List => Err(Error::UnexpectedType { expected: Kind::Unsigned, found: Kind::List }),
        }
    }
}

/// A unit code from the DLMS/COSEM unit table (IEC 62056-62), as SML carries it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Unit(pub u8);

impl Unit {
    /// Active power, watt.
    pub const W: Self = Self(27);
    /// Apparent power, volt-ampere.
    pub const VA: Self = Self(28);
    /// Reactive power, var.
    pub const VAR: Self = Self(29);
    /// Active energy, watt-hour.
    pub const WH: Self = Self(30);
    /// Apparent energy, volt-ampere-hour.
    pub const VAH: Self = Self(31);
    /// Reactive energy, var-hour.
    pub const VARH: Self = Self(32);
    /// Current, ampere.
    pub const A: Self = Self(33);
    /// Voltage, volt.
    pub const V: Self = Self(35);
    /// Frequency, hertz.
    pub const HZ: Self = Self(44);
    /// Volume, cubic metre.
    pub const M3: Self = Self(13);
    /// Temperature, degree Celsius.
    pub const CELSIUS: Self = Self(9);

    /// The unit's symbol, if this crate knows it.
    pub const fn symbol(self) -> Option<&'static str> {
        Some(match self.0 {
            27 => "W",
            28 => "VA",
            29 => "var",
            30 => "Wh",
            31 => "VAh",
            32 => "varh",
            33 => "A",
            35 => "V",
            44 => "Hz",
            13 => "m³",
            9 => "°C",
            _ => return None,
        })
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.symbol() {
            Some(s) => f.write_str(s),
            None => write!(f, "unit({})", self.0),
        }
    }
}

/// An exact measured quantity: `mantissa × 10^exponent` in `unit`.
///
/// Never a float (decision D-004): a meter reading is evidence for an invoice, and
/// `0.1 + 0.2` must not be a billing question. [`Display`](fmt::Display) prints the exact
/// decimal, e.g. `12345.6 Wh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quantity {
    /// The raw value from the meter.
    pub mantissa: i128,
    /// The scaler from the meter (`SML_ListEntry.scaler`), 0 when absent.
    pub exponent: i8,
    /// The unit, when the meter sent one.
    pub unit: Option<Unit>,
}

impl Quantity {
    /// The value in units of `10^exponent`, i.e. scaled to `exponent` decimal places.
    /// Returns `None` if the result does not fit an `i128`.
    pub fn to_scale(self, exponent: i8) -> Option<i128> {
        let diff = i32::from(self.exponent) - i32::from(exponent);
        if diff >= 0 {
            10i128.checked_pow(diff.unsigned_abs()).and_then(|p| self.mantissa.checked_mul(p))
        } else {
            let p = 10i128.checked_pow(diff.unsigned_abs())?;
            (self.mantissa % p == 0).then(|| self.mantissa / p)
        }
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Digits of |mantissa|, most significant first, without allocating.
        let mut digits = [0u8; 40];
        let mut n = self.mantissa.unsigned_abs();
        let mut len = 0usize;
        loop {
            if let Some(slot) = digits.get_mut(len) {
                *slot = b'0' + (n % 10) as u8;
            }
            len += 1;
            n /= 10;
            if n == 0 || len >= digits.len() {
                break;
            }
        }
        let digits = digits.get(..len).unwrap_or(&[]);
        if self.mantissa < 0 {
            f.write_str("-")?;
        }
        let exp = i32::from(self.exponent);
        if exp >= 0 {
            for d in digits.iter().rev() {
                write!(f, "{}", char::from(*d))?;
            }
            for _ in 0..exp {
                f.write_str("0")?;
            }
        } else {
            let frac = exp.unsigned_abs() as usize;
            if len <= frac {
                f.write_str("0.")?;
                for _ in len..frac {
                    f.write_str("0")?;
                }
                for d in digits.iter().rev() {
                    write!(f, "{}", char::from(*d))?;
                }
            } else {
                for (i, d) in digits.iter().rev().enumerate() {
                    if i == len - frac {
                        f.write_str(".")?;
                    }
                    write!(f, "{}", char::from(*d))?;
                }
            }
        }
        if let Some(unit) = self.unit {
            write!(f, " {unit}")?;
        }
        Ok(())
    }
}

/// A point in time as SML encodes it: `SML_Time`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Time {
    /// Seconds since an arbitrary, device-specific epoch (often power-up).
    SecIndex(u32),
    /// Seconds since 1970-01-01T00:00:00Z.
    Timestamp(u32),
    /// A UTC timestamp with the local offsets the device applied.
    LocalTimestamp {
        /// Seconds since 1970-01-01T00:00:00Z.
        timestamp: u32,
        /// Offset of local time from UTC, in minutes.
        local_offset_minutes: i16,
        /// Additional daylight-saving offset, in minutes.
        season_offset_minutes: i16,
    },
}

impl Time {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self> {
        r.list(2)?;
        let choice = r.unsigned()?;
        let u32_of = |v: u64| u32::try_from(v).map_err(|_| Error::ValueOutOfRange);
        let i16_of = |v: i64| i16::try_from(v).map_err(|_| Error::ValueOutOfRange);
        match choice {
            1 => Ok(Self::SecIndex(u32_of(r.unsigned()?)?)),
            2 => Ok(Self::Timestamp(u32_of(r.unsigned()?)?)),
            3 => {
                r.list(3)?;
                Ok(Self::LocalTimestamp {
                    timestamp: u32_of(r.unsigned()?)?,
                    local_offset_minutes: i16_of(r.integer()?)?,
                    season_offset_minutes: i16_of(r.integer()?)?,
                })
            }
            other => Err(Error::UnknownTimeChoice(other)),
        }
    }

    pub(crate) fn read_opt(r: &mut Reader<'_>) -> Result<Option<Self>> {
        if r.absent() { Ok(None) } else { Self::read(r).map(Some) }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::ToString;

    fn q(mantissa: i128, exponent: i8) -> std::string::String {
        Quantity { mantissa, exponent, unit: None }.to_string()
    }

    #[test]
    fn displays_exact_decimals() {
        assert_eq!(q(123_456, -1), "12345.6");
        assert_eq!(q(5, -3), "0.005");
        assert_eq!(q(-42, 0), "-42");
        assert_eq!(q(7, 2), "700");
        assert_eq!(q(0, -2), "0.00");
        assert_eq!(Quantity { mantissa: 15, exponent: -1, unit: Some(Unit::WH) }.to_string(), "1.5 Wh");
    }

    #[test]
    fn rescales_without_rounding() {
        let e = Quantity { mantissa: 123_456, exponent: -1, unit: None };
        assert_eq!(e.to_scale(-3), Some(12_345_600));
        assert_eq!(e.to_scale(-1), Some(123_456));
        assert_eq!(e.to_scale(0), None, "12345.6 is not a whole number");
    }
}
