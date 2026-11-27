//! Write meter telegrams: for tests, simulators and fixtures.
//!
//! [`Telegram`] writes what a basic meter pushes on its optical interface: an
//! `OpenResponse`, one `GetListResponse` with the readings, and a `CloseResponse`, each
//! with a correct message CRC. Frame the result with [`encode_frame`](crate::encode_frame).
//!
//! This is a simulator, not a model of any particular meter. Real devices differ in
//! which optional fields they send; the real-meter corpus is where those differences
//! are pinned down.

use crate::crc::crc16;
use crate::message::tag;
use crate::tl::Writer;
use crate::{Obis, Result, Unit};

/// One reading in a simulated `GetListResponse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading<'a> {
    /// A numeric value with unit and decimal exponent.
    Number {
        /// What the value is.
        obis: Obis,
        /// The unit.
        unit: Unit,
        /// The decimal exponent (`SML_ListEntry.scaler`).
        scaler: i8,
        /// The raw value.
        value: i64,
    },
    /// A byte-string value (identifiers).
    Bytes {
        /// What the value is.
        obis: Obis,
        /// The value.
        value: &'a [u8],
    },
}

/// A simulated meter telegram.
#[derive(Clone, Copy, Debug)]
pub struct Telegram<'a> {
    /// The meter's server ID (10 bytes on German meters).
    pub server_id: &'a [u8],
    /// The file ID shared by the three messages.
    pub file_id: &'a [u8],
    /// The readings.
    pub readings: &'a [Reading<'a>],
}

impl Telegram<'_> {
    /// Write the three messages into `out`. Returns the number of bytes written: the
    /// unframed payload.
    pub fn write(&self, out: &mut [u8]) -> Result<usize> {
        let mut w = Writer::new(out);
        self.message(&mut w, 0, |w| {
            w.unsigned(u64::from(tag::OPEN_RESPONSE), 4)?;
            w.list(6)?;
            w.absent()?; // codepage
            w.absent()?; // clientId
            w.octet_string(self.file_id)?;
            w.octet_string(self.server_id)?;
            w.absent()?; // refTime
            w.absent() // smlVersion
        })?;
        self.message(&mut w, 1, |w| {
            w.unsigned(u64::from(tag::GET_LIST_RESPONSE), 4)?;
            w.list(7)?;
            w.absent()?; // clientId
            w.octet_string(self.server_id)?;
            w.octet_string(&[1, 0, 98, 11, 0, 255])?; // listName
            w.list(2)?; // actSensorTime: secIndex
            w.unsigned(1, 1)?;
            w.unsigned(0x0001_0203, 4)?;
            w.list(self.readings.len())?;
            for reading in self.readings {
                w.list(7)?;
                match *reading {
                    Reading::Number { obis, unit, scaler, value } => {
                        w.octet_string(&obis.0)?;
                        w.absent()?; // status
                        w.absent()?; // valTime
                        w.unsigned(u64::from(unit.0), 1)?;
                        w.integer(i64::from(scaler), 1)?;
                        w.integer(value, 8)?;
                    }
                    Reading::Bytes { obis, value } => {
                        w.octet_string(&obis.0)?;
                        w.absent()?;
                        w.absent()?;
                        w.absent()?;
                        w.absent()?;
                        w.octet_string(value)?;
                    }
                }
                w.absent()?; // valueSignature
            }
            w.absent()?; // listSignature
            w.absent() // actGatewayTime
        })?;
        self.message(&mut w, 2, |w| {
            w.unsigned(u64::from(tag::CLOSE_RESPONSE), 4)?;
            w.list(1)?;
            w.absent()
        })?;
        Ok(w.position())
    }

    fn message(
        &self,
        w: &mut Writer<'_>,
        n: u8,
        body: impl FnOnce(&mut Writer<'_>) -> Result<()>,
    ) -> Result<()> {
        let start = w.position();
        w.list(6)?;
        let mut tx = [0u8; 8];
        let id_len = self.file_id.len().min(7);
        if let (Some(dst), Some(src)) = (tx.get_mut(..id_len), self.file_id.get(..id_len)) {
            dst.copy_from_slice(src);
        }
        if let Some(last) = tx.get_mut(id_len) {
            *last = n;
        }
        w.octet_string(tx.get(..=id_len).unwrap_or(&[]))?;
        w.unsigned(0, 1)?; // groupNo
        w.unsigned(0, 1)?; // abortOnError
        w.list(2)?;
        body(w)?;
        let crc = crc16(w.written().get(start..).unwrap_or(&[]));
        w.unsigned(u64::from(crc.swap_bytes()), 2)?;
        w.end_of_message()
    }
}
