use core::fmt;

use crate::Error;

/// An OBIS code (IEC 62056-61): the six-byte name of a measured quantity.
///
/// Displays as `A-B:C.D.E*F`, e.g. `1-0:1.8.0*255` for imported active energy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Obis(pub [u8; 6]);

impl Obis {
    /// `1-0:1.8.0*255`: active energy imported (A+), total.
    pub const ENERGY_IMPORT: Self = Self([1, 0, 1, 8, 0, 255]);
    /// `1-0:1.8.1*255`: active energy imported, tariff 1.
    pub const ENERGY_IMPORT_T1: Self = Self([1, 0, 1, 8, 1, 255]);
    /// `1-0:1.8.2*255`: active energy imported, tariff 2.
    pub const ENERGY_IMPORT_T2: Self = Self([1, 0, 1, 8, 2, 255]);
    /// `1-0:2.8.0*255`: active energy exported (A−), total.
    pub const ENERGY_EXPORT: Self = Self([1, 0, 2, 8, 0, 255]);
    /// `1-0:16.7.0*255`: active power, sum of phases (positive = import).
    pub const POWER: Self = Self([1, 0, 16, 7, 0, 255]);
    /// `1-0:36.7.0*255`: active power, phase L1.
    pub const POWER_L1: Self = Self([1, 0, 36, 7, 0, 255]);
    /// `1-0:56.7.0*255`: active power, phase L2.
    pub const POWER_L2: Self = Self([1, 0, 56, 7, 0, 255]);
    /// `1-0:76.7.0*255`: active power, phase L3.
    pub const POWER_L3: Self = Self([1, 0, 76, 7, 0, 255]);
    /// `1-0:0.0.9*255`: the device identifier (server ID).
    pub const DEVICE_ID: Self = Self([1, 0, 0, 0, 9, 255]);
    /// `129-129:199.130.3*255`: the manufacturer identifier.
    pub const MANUFACTURER: Self = Self([129, 129, 199, 130, 3, 255]);
    /// `1-0:96.50.1*1`: the manufacturer identifier as some meters label it.
    pub const MANUFACTURER_ALT: Self = Self([1, 0, 96, 50, 1, 1]);
    /// `1-0:96.1.0*255`: the meter's serial number.
    pub const SERIAL: Self = Self([1, 0, 96, 1, 0, 255]);

    /// The OBIS code in `bytes`, which must be exactly six bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        <[u8; 6]>::try_from(bytes).map(Self).map_err(|_| Error::ObisLength(bytes.len()))
    }
}

impl fmt::Display for Obis {
    #[allow(clippy::many_single_char_names)] // A to F are the standard's names.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a}-{b}:{c}.{d}.{e}*{g}")
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::ToString;

    #[test]
    fn displays_in_reduced_id_notation() {
        assert_eq!(Obis::ENERGY_IMPORT.to_string(), "1-0:1.8.0*255");
        assert_eq!(Obis::MANUFACTURER.to_string(), "129-129:199.130.3*255");
    }

    #[test]
    fn rejects_wrong_length() {
        assert_eq!(Obis::from_bytes(&[1, 2, 3]), Err(Error::ObisLength(3)));
    }
}
