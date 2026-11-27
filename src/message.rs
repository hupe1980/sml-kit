//! SML messages: `SML_Message` and the bodies a meter sends when it is read out.
//!
//! ```text
//! SML_Message ::= List(6) {
//!     transactionId  Octet String
//!     groupNo        Unsigned8
//!     abortOnError   Unsigned8
//!     messageBody    List(2) { tag Unsigned32, body … }
//!     crc16          Unsigned16
//!     endOfSmlMsg    0x00
//! }
//! ```
//!
//! A meter's push telegram is usually three messages: an `OpenResponse`, a
//! `GetListResponse` with the readings, and a `CloseResponse`. Bodies this crate does
//! not type yet are kept as [`Body::Other`] with their raw bytes.

use crate::crc::{CrcCheck, crc16};
use crate::tl::Reader;
use crate::value::{Quantity, SmlValue, Time, Unit};
use crate::{Error, Obis, Result};

/// Message body tags (`SML_MessageBody` choice).
pub mod tag {
    /// `SML_PublicOpen.Req`.
    pub const OPEN_REQUEST: u32 = 0x0000_0100;
    /// `SML_PublicOpen.Res`.
    pub const OPEN_RESPONSE: u32 = 0x0000_0101;
    /// `SML_PublicClose.Req`.
    pub const CLOSE_REQUEST: u32 = 0x0000_0200;
    /// `SML_PublicClose.Res`.
    pub const CLOSE_RESPONSE: u32 = 0x0000_0201;
    /// `SML_GetProfilePack.Res`.
    pub const GET_PROFILE_PACK_RESPONSE: u32 = 0x0000_0301;
    /// `SML_GetProfileList.Res`.
    pub const GET_PROFILE_LIST_RESPONSE: u32 = 0x0000_0401;
    /// `SML_GetProcParameter.Res`.
    pub const GET_PROC_PARAMETER_RESPONSE: u32 = 0x0000_0501;
    /// `SML_GetList.Req`.
    pub const GET_LIST_REQUEST: u32 = 0x0000_0700;
    /// `SML_GetList.Res`.
    pub const GET_LIST_RESPONSE: u32 = 0x0000_0701;
    /// `SML_Attention.Res`.
    pub const ATTENTION_RESPONSE: u32 = 0x0000_FF01;
}

/// How messages are checked while parsing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseOptions {
    /// How each message's CRC is checked. [`CrcCheck::Strict`] by default.
    pub message_crc: CrcCheck,
}

/// One SML message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message<'a> {
    /// Identifies a request and its response.
    pub transaction_id: &'a [u8],
    /// Groups messages that belong together.
    pub group_no: u8,
    /// What the receiver does when this message fails (0 = continue).
    pub abort_on_error: u8,
    /// The message body.
    pub body: Body<'a>,
}

/// A message body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Body<'a> {
    /// Opens an SML file.
    OpenResponse(OpenResponse<'a>),
    /// Closes an SML file.
    CloseResponse(CloseResponse<'a>),
    /// Readings: a list of named values.
    GetListResponse(GetListResponse<'a>),
    /// An error or status code from the device.
    Attention(Attention<'a>),
    /// A body this crate does not type yet, with its raw bytes.
    Other {
        /// The body's tag.
        tag: u32,
        /// The body's encoded value, TL bytes included.
        raw: &'a [u8],
    },
}

/// `SML_PublicOpen.Res`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenResponse<'a> {
    /// The code page, when not the default (ISO 8859-15).
    pub codepage: Option<&'a [u8]>,
    /// The client the response is for.
    pub client_id: Option<&'a [u8]>,
    /// The file identifier from the request.
    pub req_file_id: &'a [u8],
    /// The device that answered.
    pub server_id: &'a [u8],
    /// The device's time reference.
    pub ref_time: Option<Time>,
    /// The SML version, when stated.
    pub sml_version: Option<u8>,
}

/// `SML_PublicClose.Res`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseResponse<'a> {
    /// A signature over the whole file, when the device signs.
    pub global_signature: Option<&'a [u8]>,
}

/// `SML_Attention.Res`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attention<'a> {
    /// The device that answered.
    pub server_id: &'a [u8],
    /// The attention number (an OBIS-like code for the error or status).
    pub number: &'a [u8],
    /// A human-readable message, when the device sends one.
    pub message: Option<&'a [u8]>,
}

/// `SML_GetList.Res`: the readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GetListResponse<'a> {
    /// The client the response is for.
    pub client_id: Option<&'a [u8]>,
    /// The device that answered, usually the meter's server ID.
    pub server_id: &'a [u8],
    /// The list's name, an OBIS code when present.
    pub list_name: Option<&'a [u8]>,
    /// The sensor's time when the values were captured.
    pub act_sensor_time: Option<Time>,
    /// The entries. Parsed lazily: iterate to read them.
    pub entries: ListEntries<'a>,
    /// A signature over the list, when the device signs.
    pub list_signature: Option<&'a [u8]>,
    /// The gateway's time, when a gateway relayed the list.
    pub act_gateway_time: Option<Time>,
}

impl<'a> GetListResponse<'a> {
    /// The first entry named `obis`, if any.
    pub fn get(&self, obis: Obis) -> Option<ListEntry<'a>> {
        self.entries.into_iter().filter_map(core::result::Result::ok).find(|e| e.obis == obis)
    }
}

/// The entries of a [`GetListResponse`], parsed one at a time without allocating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListEntries<'a> {
    raw: &'a [u8],
    count: usize,
}

impl ListEntries<'_> {
    /// How many entries the list declares.
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Whether the list is empty.
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }
}

impl<'a> IntoIterator for ListEntries<'a> {
    type Item = Result<ListEntry<'a>>;
    type IntoIter = ListEntryIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        ListEntryIter { r: Reader::new(self.raw), left: self.count }
    }
}

/// Iterator over [`ListEntries`].
#[derive(Clone, Debug)]
pub struct ListEntryIter<'a> {
    r: Reader<'a>,
    left: usize,
}

impl<'a> Iterator for ListEntryIter<'a> {
    type Item = Result<ListEntry<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        let item = ListEntry::read(&mut self.r);
        if item.is_err() {
            self.left = 0;
        }
        Some(item)
    }
}

/// `SML_ListEntry`: one named value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListEntry<'a> {
    /// What the value is.
    pub obis: Obis,
    /// Device-specific status bits.
    pub status: Option<u64>,
    /// When the value was captured.
    pub val_time: Option<Time>,
    /// The unit of a numeric value.
    pub unit: Option<Unit>,
    /// The decimal exponent of a numeric value.
    pub scaler: Option<i8>,
    /// The value.
    pub value: SmlValue<'a>,
    /// A signature over the value, when the device signs.
    pub value_signature: Option<&'a [u8]>,
}

impl<'a> ListEntry<'a> {
    fn read(r: &mut Reader<'a>) -> Result<Self> {
        r.list(7)?;
        let obis = Obis::from_bytes(r.octet_string()?)?;
        let status = r.opt_unsigned()?;
        let val_time = Time::read_opt(r)?;
        let unit = r
            .opt_unsigned()?
            .map(|u| u8::try_from(u).map(Unit))
            .transpose()
            .map_err(|_| Error::ValueOutOfRange)?;
        let scaler = r.opt_integer()?.map(i8::try_from).transpose().map_err(|_| Error::ValueOutOfRange)?;
        let value = SmlValue::read(r)?;
        let value_signature = r.opt_octet_string()?;
        Ok(Self { obis, status, val_time, unit, scaler, value, value_signature })
    }

    /// The value as an exact [`Quantity`], when it is numeric.
    pub fn quantity(&self) -> Option<Quantity> {
        let mantissa = match self.value {
            SmlValue::Int(v) => i128::from(v),
            SmlValue::Uint(v) => i128::from(v),
            SmlValue::Bool(_) | SmlValue::Bytes(_) => return None,
        };
        Some(Quantity { mantissa, exponent: self.scaler.unwrap_or(0), unit: self.unit })
    }
}

impl<'a> Message<'a> {
    /// Parse one message at the reader's position and check its CRC.
    pub fn read(r: &mut Reader<'a>, options: ParseOptions) -> Result<Self> {
        let start = r.position();
        r.list(6)?;
        let transaction_id = r.octet_string()?;
        let group_no = u8::try_from(r.unsigned()?).map_err(|_| Error::ValueOutOfRange)?;
        let abort_on_error = u8::try_from(r.unsigned()?).map_err(|_| Error::ValueOutOfRange)?;
        let body = Body::read(r)?;
        let crc_end = r.position();
        let found = u16::try_from(r.unsigned()?).map_err(|_| Error::ValueOutOfRange)?;
        let computed = crc16(r.slice(start, crc_end)?);
        if !options.message_crc.accepts(computed, found) {
            return Err(Error::MessageCrc { computed, found });
        }
        r.end_of_message()?;
        Ok(Self { transaction_id, group_no, abort_on_error, body })
    }
}

impl<'a> Body<'a> {
    fn read(r: &mut Reader<'a>) -> Result<Self> {
        r.list(2)?;
        let tag = u32::try_from(r.unsigned()?).map_err(|_| Error::ValueOutOfRange)?;
        Ok(match tag {
            tag::OPEN_RESPONSE => {
                r.list(6)?;
                Self::OpenResponse(OpenResponse {
                    codepage: r.opt_octet_string()?,
                    client_id: r.opt_octet_string()?,
                    req_file_id: r.octet_string()?,
                    server_id: r.octet_string()?,
                    ref_time: Time::read_opt(r)?,
                    sml_version: r
                        .opt_unsigned()?
                        .map(u8::try_from)
                        .transpose()
                        .map_err(|_| Error::ValueOutOfRange)?,
                })
            }
            tag::CLOSE_RESPONSE => {
                r.list(1)?;
                Self::CloseResponse(CloseResponse { global_signature: r.opt_octet_string()? })
            }
            tag::GET_LIST_RESPONSE => {
                r.list(7)?;
                let client_id = r.opt_octet_string()?;
                let server_id = r.octet_string()?;
                let list_name = r.opt_octet_string()?;
                let act_sensor_time = Time::read_opt(r)?;
                let count = r.list_any()?;
                let from = r.position();
                for _ in 0..count {
                    r.skip()?;
                }
                let entries = ListEntries { raw: r.slice(from, r.position())?, count };
                Self::GetListResponse(GetListResponse {
                    client_id,
                    server_id,
                    list_name,
                    act_sensor_time,
                    entries,
                    list_signature: r.opt_octet_string()?,
                    act_gateway_time: Time::read_opt(r)?,
                })
            }
            tag::ATTENTION_RESPONSE => {
                r.list(4)?;
                let server_id = r.octet_string()?;
                let number = r.octet_string()?;
                let message = r.opt_octet_string()?;
                // attentionDetails (an SML_Tree) is skipped until a meter needs it.
                r.skip()?;
                Self::Attention(Attention { server_id, number, message })
            }
            other => {
                let from = r.position();
                r.skip()?;
                Self::Other { tag: other, raw: r.slice(from, r.position())? }
            }
        })
    }
}

/// The messages of one SML file (one transport payload).
///
/// Stops after the first error: past a malformed message there is no reliable way to
/// find the next one.
#[derive(Clone, Debug)]
pub struct Messages<'a> {
    r: Reader<'a>,
    options: ParseOptions,
    done: bool,
}

impl<'a> Messages<'a> {
    /// Messages in `payload`, parsed with `options`.
    pub const fn new(payload: &'a [u8], options: ParseOptions) -> Self {
        Self { r: Reader::new(payload), options, done: false }
    }
}

impl<'a> Iterator for Messages<'a> {
    type Item = Result<Message<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done || self.r.is_empty() {
            return None;
        }
        let item = Message::read(&mut self.r, self.options);
        self.done = item.is_err();
        Some(item)
    }
}
