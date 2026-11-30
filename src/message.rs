//! SML messages: `SML_Message`, the bodies a meter and a client exchange, and the options
//! that decide how strictly they are read.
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
//! `GetListResponse` with the readings, and a `CloseResponse`. A client on the LMN sends
//! `OpenRequest`, `GetListRequest` and `CloseRequest`. Bodies this crate does not type (the COSEM
//! bodies) are kept as [`Body::Other`] with their raw bytes.

use core::fmt;

use crate::crc::{CrcCheck, kermit, x25};
use crate::seq::{Ctx, Element, Seq};
use crate::tl::{Kind, Reader, Writer};
use crate::tree::{NameList, PeriodEntries, Tree};
use crate::value::{Quantity, SmlValue, Time, Unit};
use crate::{Error, GetProfilePackResponse, Obis, Result, ServerId};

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
    /// `SML_GetProfilePack.Req`.
    pub const GET_PROFILE_PACK_REQUEST: u32 = 0x0000_0300;
    /// `SML_GetProfilePack.Res`.
    pub const GET_PROFILE_PACK_RESPONSE: u32 = 0x0000_0301;
    /// `SML_GetProfileList.Req`.
    pub const GET_PROFILE_LIST_REQUEST: u32 = 0x0000_0400;
    /// `SML_GetProfileList.Res`.
    pub const GET_PROFILE_LIST_RESPONSE: u32 = 0x0000_0401;
    /// `SML_GetProcParameter.Req`.
    pub const GET_PROC_PARAMETER_REQUEST: u32 = 0x0000_0500;
    /// `SML_GetProcParameter.Res`.
    pub const GET_PROC_PARAMETER_RESPONSE: u32 = 0x0000_0501;
    /// `SML_SetProcParameter.Req`.
    pub const SET_PROC_PARAMETER_REQUEST: u32 = 0x0000_0600;
    /// `SML_GetList.Req`.
    pub const GET_LIST_REQUEST: u32 = 0x0000_0700;
    /// `SML_GetList.Res`.
    pub const GET_LIST_RESPONSE: u32 = 0x0000_0701;
    /// `SML_Attention.Res`.
    pub const ATTENTION_RESPONSE: u32 = 0x0000_FF01;
}

/// How messages are read: how strictly the CRC is checked, and which named meter
/// deviations are tolerated.
///
/// The default is strict: the specification, nothing else. A meter that deviates is read
/// by naming the deviation, so it stays visible:
///
/// ```
/// use sml_kit::{CrcCheck, ParseOptions};
///
/// let strict = ParseOptions::default();
/// let holley = ParseOptions::lenient();                 // KERMIT CRC, time without choice
/// let dzg = ParseOptions::default().with_dzg_power(true); // DZG DVS74 sign bug
/// let damaged = ParseOptions { crc: CrcCheck::Off, ..ParseOptions::default() };
/// # let _ = (strict, holley, dzg, damaged);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParseOptions {
    /// How each message's CRC is checked. [`CrcCheck::Strict`] by default.
    pub crc: CrcCheck,
    /// Accept a bare `Unsigned` where an `SML_Time` belongs and read it as a seconds
    /// index. Some Holley DTZ541 and DDZ285 omit the time's choice tag. Off by default.
    pub bare_time: bool,
    /// Correct the DZG DVS74 power sign bug. Off by default, and not part of
    /// [`ParseOptions::lenient`], because it changes values.
    ///
    /// Affected DZG meters send a positive power of 327.68 W or more (scaler −2) as a
    /// short *signed* integer, so 356.24 W reads −299.12 W. With this set, a negative
    /// `Integer` of 1–3 bytes for active power (`1-0:16.7.0`, `36.7.0`, `56.7.0`,
    /// `76.7.0`) is read as the unsigned number of the same bytes, in lists whose server
    /// ID names manufacturer `DZG`. Affected meters send genuine negatives in 4 bytes or
    /// more, which stay negative.
    ///
    /// Only set it for a meter that shows the bug: a DZG meter with fixed firmware may
    /// send a genuine negative power in 2 bytes, which this would corrupt.
    pub dzg_power: bool,
}

impl ParseOptions {
    /// Every allowance that does not change a value: [`CrcCheck::Lenient`] (KERMIT or
    /// either byte order) and [`ParseOptions::bare_time`].
    pub const fn lenient() -> Self {
        Self { crc: CrcCheck::Lenient, bare_time: true, dzg_power: false }
    }

    /// These options with the DZG power correction set or cleared.
    #[must_use]
    pub const fn with_dzg_power(mut self, on: bool) -> Self {
        self.dzg_power = on;
        self
    }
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
    /// A client opens an SML file.
    OpenRequest(OpenRequest<'a>),
    /// The device opens an SML file.
    OpenResponse(OpenResponse<'a>),
    /// A client closes an SML file.
    CloseRequest(CloseRequest<'a>),
    /// The device closes an SML file.
    CloseResponse(CloseResponse<'a>),
    /// A client asks for a list of values.
    GetListRequest(GetListRequest<'a>),
    /// Readings: a list of named values.
    GetListResponse(GetListResponse<'a>),
    /// An error or status code from the device. Also the answer to a set request.
    Attention(Attention<'a>),
    /// A client asks for parameters.
    GetProcParameterRequest(GetProcParameterRequest<'a>),
    /// Parameters: a tree of named values.
    GetProcParameterResponse(GetProcParameterResponse<'a>),
    /// A client sets parameters. The device answers with an [`Attention`].
    SetProcParameterRequest(SetProcParameterRequest<'a>),
    /// A client asks for a profile as one packed response (`SML_GetProfilePack.Req`).
    GetProfilePackRequest(GetProfileRequest<'a>),
    /// A client asks for a profile as a list of periods (`SML_GetProfileList.Req`).
    GetProfileListRequest(GetProfileRequest<'a>),
    /// One period of a profile, e.g. one logbook entry.
    GetProfileListResponse(GetProfileListResponse<'a>),
    /// A whole profile: column headers once, then rows of values.
    GetProfilePackResponse(GetProfilePackResponse<'a>),
    /// A body this crate does not type, with its raw bytes: the COSEM bodies, for which
    /// no real use was found.
    Other {
        /// The body's tag.
        tag: u32,
        /// The body's encoded value, TL bytes included.
        raw: &'a [u8],
    },
}

/// Formats an optional secret without its content.
struct Redacted(bool);

impl fmt::Debug for Redacted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0 { "Some(<redacted>)" } else { "None" })
    }
}

/// `SML_PublicOpen.Req`. `Debug` does not print the password.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct OpenRequest<'a> {
    /// The code page, when not the default (ISO 8859-15).
    pub codepage: Option<&'a [u8]>,
    /// The client opening the file.
    pub client_id: &'a [u8],
    /// The file identifier the responses repeat.
    pub req_file_id: &'a [u8],
    /// The device addressed, when there is more than one.
    pub server_id: Option<ServerId<'a>>,
    /// The user name, when the device requires one.
    pub username: Option<&'a [u8]>,
    /// The password, when the device requires one.
    pub password: Option<&'a [u8]>,
    /// The SML version, when stated (absent means version 1).
    pub sml_version: Option<u8>,
}

impl fmt::Debug for OpenRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenRequest")
            .field("codepage", &self.codepage)
            .field("client_id", &self.client_id)
            .field("req_file_id", &self.req_file_id)
            .field("server_id", &self.server_id)
            .field("username", &self.username)
            .field("password", &Redacted(self.password.is_some()))
            .field("sml_version", &self.sml_version)
            .finish()
    }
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
    pub server_id: ServerId<'a>,
    /// The device's time reference.
    pub ref_time: Option<Time>,
    /// The SML version, when stated.
    pub sml_version: Option<u8>,
}

/// `SML_PublicClose.Req`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseRequest<'a> {
    /// A signature over the whole file, when the client signs. Not verified.
    pub global_signature: Option<&'a [u8]>,
}

/// `SML_PublicClose.Res`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseResponse<'a> {
    /// A signature over the whole file, when the device signs. **Not verified** by this
    /// crate.
    pub global_signature: Option<&'a [u8]>,
}

/// `SML_GetList.Req`. `Debug` does not print the password.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GetListRequest<'a> {
    /// The client asking.
    pub client_id: &'a [u8],
    /// The device addressed, when there is more than one.
    pub server_id: Option<ServerId<'a>>,
    /// The user name, when the device requires one.
    pub username: Option<&'a [u8]>,
    /// The password, when the device requires one.
    pub password: Option<&'a [u8]>,
    /// The list asked for, an OBIS code; absent for the default list.
    pub list_name: Option<&'a [u8]>,
}

impl fmt::Debug for GetListRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GetListRequest")
            .field("client_id", &self.client_id)
            .field("server_id", &self.server_id)
            .field("username", &self.username)
            .field("password", &Redacted(self.password.is_some()))
            .field("list_name", &self.list_name)
            .finish()
    }
}

/// `SML_Attention.Res`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attention<'a> {
    /// The device that answered.
    pub server_id: ServerId<'a>,
    /// The attention number, see [`attention`](crate::attention).
    pub number: &'a [u8],
    /// A human-readable message, when the device sends one.
    pub message: Option<&'a [u8]>,
    /// `attentionDetails`, an `SML_Tree`, as its raw bytes.
    pub details: Option<&'a [u8]>,
}

impl Attention<'_> {
    /// What the attention number means, for the standard numbers.
    pub fn description(&self) -> Option<&'static str> {
        crate::attention::describe(self.number)
    }
}

/// `SML_GetProcParameter.Req`. `Debug` does not print the password.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GetProcParameterRequest<'a> {
    /// The device addressed, when there is more than one.
    pub server_id: Option<ServerId<'a>>,
    /// The user name, when the device requires one.
    pub username: Option<&'a [u8]>,
    /// The password, when the device requires one.
    pub password: Option<&'a [u8]>,
    /// The path to the parameter, root first (e.g. `[81 81 C7 82 01 FF]`).
    pub tree_path: NameList<'a>,
    /// One attribute of the parameter, when only that one is asked for.
    pub attribute: Option<&'a [u8]>,
}

impl fmt::Debug for GetProcParameterRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GetProcParameterRequest")
            .field("server_id", &self.server_id)
            .field("username", &self.username)
            .field("password", &Redacted(self.password.is_some()))
            .field("tree_path", &self.tree_path)
            .field("attribute", &self.attribute)
            .finish()
    }
}

/// `SML_GetProcParameter.Res`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GetProcParameterResponse<'a> {
    /// The device that answered.
    pub server_id: ServerId<'a>,
    /// The path asked for.
    pub tree_path: NameList<'a>,
    /// The parameters.
    pub tree: Tree<'a>,
}

/// `SML_SetProcParameter.Req`. `Debug` does not print the password.
///
/// Writes change the meter: tariff, INFO interface, PIN and its protection, tamper
/// detection (FNN Lastenheft EDL Tab. 19). The meter decides whether the request is
/// allowed and answers with an [`Attention`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SetProcParameterRequest<'a> {
    /// The device addressed, when there is more than one.
    pub server_id: Option<ServerId<'a>>,
    /// The user name, when the device requires one.
    pub username: Option<&'a [u8]>,
    /// The password, when the device requires one.
    pub password: Option<&'a [u8]>,
    /// The path to the parameter, root first.
    pub tree_path: NameList<'a>,
    /// The new values.
    pub tree: Tree<'a>,
}

impl fmt::Debug for SetProcParameterRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SetProcParameterRequest")
            .field("server_id", &self.server_id)
            .field("username", &self.username)
            .field("password", &Redacted(self.password.is_some()))
            .field("tree_path", &self.tree_path)
            .field("tree", &self.tree)
            .finish()
    }
}

/// `SML_GetProfilePack.Req` and `SML_GetProfileList.Req`, which share one grammar.
/// `Debug` does not print the password.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GetProfileRequest<'a> {
    /// The device addressed, when there is more than one.
    pub server_id: Option<ServerId<'a>>,
    /// The user name, when the device requires one.
    pub username: Option<&'a [u8]>,
    /// The password, when the device requires one.
    pub password: Option<&'a [u8]>,
    /// Whether raw data is wanted too.
    pub with_rawdata: Option<bool>,
    /// The first period (absent: from the oldest).
    pub begin_time: Option<Time>,
    /// The last period (absent: up to the newest).
    pub end_time: Option<Time>,
    /// The profile, e.g. the EDL logbook `[81 81 C7 89 E1 FF]`.
    pub tree_path: NameList<'a>,
    /// The objects wanted, when not all.
    pub objects: Option<NameList<'a>>,
    /// Further details, device specific.
    pub details: Option<Tree<'a>>,
}

impl fmt::Debug for GetProfileRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GetProfileRequest")
            .field("server_id", &self.server_id)
            .field("username", &self.username)
            .field("password", &Redacted(self.password.is_some()))
            .field("with_rawdata", &self.with_rawdata)
            .field("begin_time", &self.begin_time)
            .field("end_time", &self.end_time)
            .field("tree_path", &self.tree_path)
            .field("objects", &self.objects)
            .field("details", &self.details)
            .finish()
    }
}

/// `SML_GetProfileList.Res`: one period of a profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GetProfileListResponse<'a> {
    /// The device that answered.
    pub server_id: ServerId<'a>,
    /// The device's time when it answered.
    pub act_time: Time,
    /// The registration period in seconds (0: event driven).
    pub reg_period: u32,
    /// The profile.
    pub tree_path: NameList<'a>,
    /// The period's time.
    pub val_time: Time,
    /// Status bits of the period.
    pub status: u64,
    /// The period's values.
    pub entries: PeriodEntries<'a>,
    /// Raw data, when asked for.
    pub rawdata: Option<&'a [u8]>,
    /// A signature over the period, when the device signs. **Not verified** by this crate.
    pub period_signature: Option<&'a [u8]>,
}

/// `SML_GetList.Res`: the readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GetListResponse<'a> {
    /// The client the response is for.
    pub client_id: Option<&'a [u8]>,
    /// The device that answered, usually the meter's server ID.
    pub server_id: ServerId<'a>,
    /// The list's name, an OBIS code when present.
    pub list_name: Option<&'a [u8]>,
    /// The sensor's time when the values were captured.
    pub act_sensor_time: Option<Time>,
    /// The entries. Parsed lazily: iterate to read them.
    pub entries: ListEntries<'a>,
    /// A signature over the list, when the device signs. **Not verified** by this crate.
    pub list_signature: Option<&'a [u8]>,
    /// The gateway's time, when a gateway relayed the list.
    pub act_gateway_time: Option<Time>,
}

impl<'a> GetListResponse<'a> {
    /// The first entry named `obis`, if any.
    pub fn get(&self, obis: Obis) -> Option<ListEntry<'a>> {
        self.entries.iter().filter_map(core::result::Result::ok).find(|e| e.obis == obis)
    }

    /// The exact value of the first entry named `obis`, when it is numeric.
    pub fn quantity(&self, obis: Obis) -> Option<Quantity> {
        self.get(obis).and_then(|e| e.quantity())
    }
}

/// The entries of a [`GetListResponse`]: parsed one at a time when decoded, or a slice
/// when built for writing.
pub type ListEntries<'a> = Seq<'a, ListEntry<'a>>;

/// `SML_ListEntry`: one named value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// A signature over the value, when the device signs. **Not verified** by this crate.
    pub value_signature: Option<&'a [u8]>,
}

impl<'a> ListEntry<'a> {
    /// A signed numeric entry (`Integer` on the wire): `value × 10^scaler` in `unit`, no
    /// status, time or signature. Power is signed; for energy registers see [`unsigned`].
    ///
    /// Set the other fields with struct update syntax:
    /// `ListEntry { status: Some(0x0104), ..ListEntry::number(..) }`.
    ///
    /// [`unsigned`]: Self::unsigned
    pub const fn number(obis: Obis, unit: Unit, scaler: i8, value: i64) -> Self {
        Self::numeric(obis, unit, scaler, SmlValue::Int(value))
    }

    /// An unsigned numeric entry (`Unsigned` on the wire), the encoding most meters use
    /// for energy registers; otherwise like [`number`](Self::number).
    ///
    /// ```
    /// use sml_kit::{ListEntry, Obis, SmlValue, Unit};
    ///
    /// const IMPORT: ListEntry<'static> = ListEntry::unsigned(Obis::ENERGY_IMPORT, Unit::WH, -1, 123_456_789);
    /// assert_eq!(IMPORT.value, SmlValue::Uint(123_456_789));
    /// assert_eq!(IMPORT.quantity().unwrap().to_string(), "12345678.9 Wh");
    /// ```
    pub const fn unsigned(obis: Obis, unit: Unit, scaler: i8, value: u64) -> Self {
        Self::numeric(obis, unit, scaler, SmlValue::Uint(value))
    }

    const fn numeric(obis: Obis, unit: Unit, scaler: i8, value: SmlValue<'a>) -> Self {
        Self {
            obis,
            status: None,
            val_time: None,
            unit: Some(unit),
            scaler: Some(scaler),
            value,
            value_signature: None,
        }
    }

    /// A byte-string entry (identifiers, text).
    pub const fn bytes(obis: Obis, value: &'a [u8]) -> Self {
        Self {
            obis,
            status: None,
            val_time: None,
            unit: None,
            scaler: None,
            value: SmlValue::Bytes(value),
            value_signature: None,
        }
    }
}

impl<'a> Element<'a> for ListEntry<'a> {
    fn read(r: &mut Reader<'a>, ctx: Ctx) -> Result<Self> {
        let (options, dzg) = (ctx.options, ctx.dzg);
        r.list(7)?;
        let obis = Obis::from_bytes(r.octet_string()?)?;
        let status = r.opt_unsigned()?;
        let val_time = Time::read_opt(r, options)?;
        let unit = r
            .opt_unsigned()?
            .map(|u| u8::try_from(u).map(Unit))
            .transpose()
            .map_err(|_| Error::ValueOutOfRange)?;
        let scaler = r.opt_integer()?.map(i8::try_from).transpose().map_err(|_| Error::ValueOutOfRange)?;
        let (mut value, width) = SmlValue::read(r, options)?;
        if dzg && obis.is_active_power() {
            value = dzg_unsigned(value, width);
        }
        let value_signature = r.opt_octet_string()?;
        Ok(Self { obis, status, val_time, unit, scaler, value, value_signature })
    }

    fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        ListEntry::write(self, w)
    }
}

impl ListEntry<'_> {
    /// Write the entry: status and value in the smallest width that holds them.
    pub fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        w.list(7)?;
        w.octet_string(&self.obis.0)?;
        match self.status {
            Some(s) => w.unsigned_min(s)?,
            None => w.absent()?,
        }
        Time::write_opt(self.val_time, w)?;
        match self.unit {
            Some(u) => w.unsigned(u64::from(u.0), 1)?,
            None => w.absent()?,
        }
        match self.scaler {
            Some(s) => w.integer(i64::from(s), 1)?,
            None => w.absent()?,
        }
        self.value.write(w)?;
        w.opt_octet_string(self.value_signature)
    }

    /// The value as an exact [`Quantity`], when it is numeric.
    pub fn quantity(&self) -> Option<Quantity> {
        let mantissa = self.value.as_integer()?;
        Some(Quantity { mantissa, exponent: self.scaler.unwrap_or(0), unit: self.unit })
    }
}

/// The DZG DVS74 correction: a negative `Integer` of 1–3 bytes is the unsigned number of
/// the same bytes.
fn dzg_unsigned(value: SmlValue<'_>, width: usize) -> SmlValue<'_> {
    match value {
        SmlValue::Int(v) if v < 0 && (1..=3).contains(&width) => {
            let bits = u64::from_be_bytes(v.to_be_bytes());
            SmlValue::Uint(bits & ((1u64 << (8 * width)) - 1))
        }
        other => other,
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
        let body = Body::read(r, options)?;
        let crc_end = r.position();
        // An Unsigned16 may drop its leading zero byte (ISKRA MT691 does), never add one.
        if r.clone().read_tl().is_ok_and(|tl| tl.kind == Kind::Unsigned && tl.len > 2) {
            return Err(Error::InvalidLength);
        }
        let found = u16::try_from(r.unsigned()?).map_err(|_| Error::ValueOutOfRange)?;
        let covered = r.slice(start, crc_end)?;
        let computed = x25(covered);
        let accepted = match options.crc {
            CrcCheck::Lenient => options.crc.accepts(computed, kermit(covered), found),
            check => check.accepts(computed, 0, found),
        };
        if !accepted {
            return Err(Error::MessageCrc { computed, found });
        }
        r.end_of_message()?;
        Ok(Self { transaction_id, group_no, abort_on_error, body })
    }

    /// Write the message with its CRC (CRC-16/X-25, low byte first) and end-of-message
    /// byte.
    ///
    /// Reading the result yields an equal message. The bytes may differ from the ones a
    /// message was decoded from, because integer widths are not kept. An empty optional
    /// octet string (`Some(&[])`) is written as `01`, which SML reads as absent: the two
    /// cannot be told apart on the wire.
    ///
    /// Raw parts (`Attention::details`, `Body::Other`) must each be exactly one encoded
    /// element, or the result is [`Error::InvalidLength`] and nothing is written that
    /// would carry a valid CRC over a broken structure.
    pub fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        let start = w.position();
        w.list(6)?;
        w.octet_string(self.transaction_id)?;
        w.unsigned(u64::from(self.group_no), 1)?;
        w.unsigned(u64::from(self.abort_on_error), 1)?;
        self.body.write(w)?;
        let crc = x25(w.written().get(start..).unwrap_or(&[]));
        w.unsigned(u64::from(crc.swap_bytes()), 2)?;
        w.end_of_message()
    }
}

fn read_u8(r: &mut Reader<'_>) -> Result<Option<u8>> {
    r.opt_unsigned()?.map(u8::try_from).transpose().map_err(|_| Error::ValueOutOfRange)
}

fn write_opt_u8(w: &mut Writer<'_>, v: Option<u8>) -> Result<()> {
    match v {
        Some(v) => w.unsigned(u64::from(v), 1),
        None => w.absent(),
    }
}

fn opt_server_id<'a>(r: &mut Reader<'a>) -> Result<Option<ServerId<'a>>> {
    Ok(r.opt_octet_string()?.map(ServerId::new))
}

fn write_opt_server_id(w: &mut Writer<'_>, id: Option<ServerId<'_>>) -> Result<()> {
    w.opt_octet_string(id.map(|id| id.as_bytes()))
}

impl<'a> Body<'a> {
    /// The body's tag.
    pub const fn tag(&self) -> u32 {
        match self {
            Self::OpenRequest(_) => tag::OPEN_REQUEST,
            Self::OpenResponse(_) => tag::OPEN_RESPONSE,
            Self::CloseRequest(_) => tag::CLOSE_REQUEST,
            Self::CloseResponse(_) => tag::CLOSE_RESPONSE,
            Self::GetListRequest(_) => tag::GET_LIST_REQUEST,
            Self::GetListResponse(_) => tag::GET_LIST_RESPONSE,
            Self::Attention(_) => tag::ATTENTION_RESPONSE,
            Self::GetProcParameterRequest(_) => tag::GET_PROC_PARAMETER_REQUEST,
            Self::GetProcParameterResponse(_) => tag::GET_PROC_PARAMETER_RESPONSE,
            Self::SetProcParameterRequest(_) => tag::SET_PROC_PARAMETER_REQUEST,
            Self::GetProfilePackRequest(_) => tag::GET_PROFILE_PACK_REQUEST,
            Self::GetProfileListRequest(_) => tag::GET_PROFILE_LIST_REQUEST,
            Self::GetProfileListResponse(_) => tag::GET_PROFILE_LIST_RESPONSE,
            Self::GetProfilePackResponse(_) => tag::GET_PROFILE_PACK_RESPONSE,
            Self::Other { tag, .. } => *tag,
        }
    }

    #[allow(clippy::too_many_lines)] // One arm per body tag: a table, not logic.
    fn read(r: &mut Reader<'a>, options: ParseOptions) -> Result<Self> {
        r.list(2)?;
        let tag = u32::try_from(r.unsigned()?).map_err(|_| Error::ValueOutOfRange)?;
        let ctx = Ctx::new(options);
        Ok(match tag {
            tag::OPEN_REQUEST => {
                r.list(7)?;
                Self::OpenRequest(OpenRequest {
                    codepage: r.opt_octet_string()?,
                    client_id: r.octet_string()?,
                    req_file_id: r.octet_string()?,
                    server_id: opt_server_id(r)?,
                    username: r.opt_octet_string()?,
                    password: r.opt_octet_string()?,
                    sml_version: read_u8(r)?,
                })
            }
            tag::OPEN_RESPONSE => {
                r.list(6)?;
                Self::OpenResponse(OpenResponse {
                    codepage: r.opt_octet_string()?,
                    client_id: r.opt_octet_string()?,
                    req_file_id: r.octet_string()?,
                    server_id: ServerId::new(r.octet_string()?),
                    ref_time: Time::read_opt(r, options)?,
                    sml_version: read_u8(r)?,
                })
            }
            tag::CLOSE_REQUEST => {
                r.list(1)?;
                Self::CloseRequest(CloseRequest { global_signature: r.opt_octet_string()? })
            }
            tag::CLOSE_RESPONSE => {
                r.list(1)?;
                Self::CloseResponse(CloseResponse { global_signature: r.opt_octet_string()? })
            }
            tag::GET_LIST_REQUEST => {
                r.list(5)?;
                Self::GetListRequest(GetListRequest {
                    client_id: r.octet_string()?,
                    server_id: opt_server_id(r)?,
                    username: r.opt_octet_string()?,
                    password: r.opt_octet_string()?,
                    list_name: r.opt_octet_string()?,
                })
            }
            tag::GET_LIST_RESPONSE => {
                r.list(7)?;
                let client_id = r.opt_octet_string()?;
                let server_id = ServerId::new(r.octet_string()?);
                let list_name = r.opt_octet_string()?;
                let act_sensor_time = Time::read_opt(r, options)?;
                let dzg = options.dzg_power && server_id.manufacturer() == Some("DZG");
                let entries = Seq::read(r, Ctx { dzg, ..Ctx::new(options) })?;
                Self::GetListResponse(GetListResponse {
                    client_id,
                    server_id,
                    list_name,
                    act_sensor_time,
                    entries,
                    list_signature: r.opt_octet_string()?,
                    act_gateway_time: Time::read_opt(r, options)?,
                })
            }
            tag::ATTENTION_RESPONSE => {
                r.list(4)?;
                let server_id = ServerId::new(r.octet_string()?);
                let number = r.octet_string()?;
                let message = r.opt_octet_string()?;
                let details = if r.absent() {
                    None
                } else {
                    let from = r.position();
                    r.skip()?;
                    Some(r.slice(from, r.position())?)
                };
                Self::Attention(Attention { server_id, number, message, details })
            }
            tag::GET_PROC_PARAMETER_REQUEST => {
                r.list(5)?;
                Self::GetProcParameterRequest(GetProcParameterRequest {
                    server_id: opt_server_id(r)?,
                    username: r.opt_octet_string()?,
                    password: r.opt_octet_string()?,
                    tree_path: Seq::read(r, ctx)?,
                    attribute: r.opt_octet_string()?,
                })
            }
            tag::GET_PROC_PARAMETER_RESPONSE => {
                r.list(3)?;
                Self::GetProcParameterResponse(GetProcParameterResponse {
                    server_id: ServerId::new(r.octet_string()?),
                    tree_path: Seq::read(r, ctx)?,
                    tree: Tree::read(r, ctx)?,
                })
            }
            tag::SET_PROC_PARAMETER_REQUEST => {
                r.list(5)?;
                Self::SetProcParameterRequest(SetProcParameterRequest {
                    server_id: opt_server_id(r)?,
                    username: r.opt_octet_string()?,
                    password: r.opt_octet_string()?,
                    tree_path: Seq::read(r, ctx)?,
                    tree: Tree::read(r, ctx)?,
                })
            }
            tag::GET_PROFILE_PACK_REQUEST => Self::GetProfilePackRequest(GetProfileRequest::read(r, ctx)?),
            tag::GET_PROFILE_LIST_REQUEST => Self::GetProfileListRequest(GetProfileRequest::read(r, ctx)?),
            tag::GET_PROFILE_LIST_RESPONSE => {
                r.list(9)?;
                Self::GetProfileListResponse(GetProfileListResponse {
                    server_id: ServerId::new(r.octet_string()?),
                    act_time: Time::read(r, options)?,
                    reg_period: u32::try_from(r.unsigned()?).map_err(|_| Error::ValueOutOfRange)?,
                    tree_path: Seq::read(r, ctx)?,
                    val_time: Time::read(r, options)?,
                    status: r.unsigned()?,
                    entries: Seq::read(r, ctx)?,
                    rawdata: r.opt_octet_string()?,
                    period_signature: r.opt_octet_string()?,
                })
            }
            tag::GET_PROFILE_PACK_RESPONSE => {
                Self::GetProfilePackResponse(GetProfilePackResponse::read(r, ctx)?)
            }
            other => {
                let from = r.position();
                r.skip()?;
                Self::Other { tag: other, raw: r.slice(from, r.position())? }
            }
        })
    }

    /// Write the body (`List(2) { tag, body }`).
    pub fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        w.list(2)?;
        w.unsigned(u64::from(self.tag()), 4)?;
        match *self {
            Self::OpenRequest(o) => {
                w.list(7)?;
                w.opt_octet_string(o.codepage)?;
                w.octet_string(o.client_id)?;
                w.octet_string(o.req_file_id)?;
                write_opt_server_id(w, o.server_id)?;
                w.opt_octet_string(o.username)?;
                w.opt_octet_string(o.password)?;
                write_opt_u8(w, o.sml_version)
            }
            Self::OpenResponse(o) => {
                w.list(6)?;
                w.opt_octet_string(o.codepage)?;
                w.opt_octet_string(o.client_id)?;
                w.octet_string(o.req_file_id)?;
                w.octet_string(o.server_id.as_bytes())?;
                Time::write_opt(o.ref_time, w)?;
                write_opt_u8(w, o.sml_version)
            }
            Self::CloseRequest(CloseRequest { global_signature })
            | Self::CloseResponse(CloseResponse { global_signature }) => {
                w.list(1)?;
                w.opt_octet_string(global_signature)
            }
            Self::GetListRequest(g) => {
                w.list(5)?;
                w.octet_string(g.client_id)?;
                write_opt_server_id(w, g.server_id)?;
                w.opt_octet_string(g.username)?;
                w.opt_octet_string(g.password)?;
                w.opt_octet_string(g.list_name)
            }
            Self::GetListResponse(g) => {
                w.list(7)?;
                w.opt_octet_string(g.client_id)?;
                w.octet_string(g.server_id.as_bytes())?;
                w.opt_octet_string(g.list_name)?;
                Time::write_opt(g.act_sensor_time, w)?;
                g.entries.write(w)?;
                w.opt_octet_string(g.list_signature)?;
                Time::write_opt(g.act_gateway_time, w)
            }
            Self::Attention(a) => {
                w.list(4)?;
                w.octet_string(a.server_id.as_bytes())?;
                w.octet_string(a.number)?;
                w.opt_octet_string(a.message)?;
                match a.details {
                    Some(raw) => w.raw(one_element(raw)?),
                    None => w.absent(),
                }
            }
            Self::GetProcParameterRequest(g) => {
                w.list(5)?;
                write_opt_server_id(w, g.server_id)?;
                w.opt_octet_string(g.username)?;
                w.opt_octet_string(g.password)?;
                g.tree_path.write(w)?;
                w.opt_octet_string(g.attribute)
            }
            Self::GetProcParameterResponse(g) => {
                w.list(3)?;
                w.octet_string(g.server_id.as_bytes())?;
                g.tree_path.write(w)?;
                g.tree.write(w)
            }
            Self::SetProcParameterRequest(s) => {
                w.list(5)?;
                write_opt_server_id(w, s.server_id)?;
                w.opt_octet_string(s.username)?;
                w.opt_octet_string(s.password)?;
                s.tree_path.write(w)?;
                s.tree.write(w)
            }
            Self::GetProfilePackRequest(g) | Self::GetProfileListRequest(g) => g.write(w),
            Self::GetProfileListResponse(g) => {
                w.list(9)?;
                w.octet_string(g.server_id.as_bytes())?;
                g.act_time.write(w)?;
                w.unsigned(u64::from(g.reg_period), 4)?;
                g.tree_path.write(w)?;
                g.val_time.write(w)?;
                w.unsigned(g.status, 8)?;
                g.entries.write(w)?;
                w.opt_octet_string(g.rawdata)?;
                w.opt_octet_string(g.period_signature)
            }
            Self::GetProfilePackResponse(g) => g.write(w),
            Self::Other { raw, .. } => w.raw(one_element(raw)?),
        }
    }
}

impl<'a> GetProfileRequest<'a> {
    fn read(r: &mut Reader<'a>, ctx: Ctx) -> Result<Self> {
        r.list(9)?;
        Ok(Self {
            server_id: opt_server_id(r)?,
            username: r.opt_octet_string()?,
            password: r.opt_octet_string()?,
            with_rawdata: if r.absent() { None } else { Some(r.boolean()?) },
            begin_time: Time::read_opt(r, ctx.options)?,
            end_time: Time::read_opt(r, ctx.options)?,
            tree_path: Seq::read(r, ctx)?,
            objects: Seq::read_opt(r, ctx)?,
            details: Tree::read_opt(r, ctx)?,
        })
    }

    fn write(&self, w: &mut Writer<'_>) -> Result<()> {
        w.list(9)?;
        write_opt_server_id(w, self.server_id)?;
        w.opt_octet_string(self.username)?;
        w.opt_octet_string(self.password)?;
        match self.with_rawdata {
            Some(b) => w.boolean(b)?,
            None => w.absent()?,
        }
        Time::write_opt(self.begin_time, w)?;
        Time::write_opt(self.end_time, w)?;
        self.tree_path.write(w)?;
        Seq::write_opt(self.objects, w)?;
        Tree::write_opt(self.details.as_ref(), w)
    }
}

/// `raw`, if it is exactly one encoded SML element: raw bytes written into a message must
/// not change its structure.
fn one_element(raw: &[u8]) -> Result<&[u8]> {
    let mut r = Reader::new(raw);
    r.skip()?;
    if r.is_empty() { Ok(raw) } else { Err(Error::InvalidLength) }
}

/// The messages of one SML file (one transport payload).
///
/// Stops after the first error: past a malformed message there is no reliable way to
/// find the next one. [`Messages::offset`] says where it was.
#[derive(Clone, Debug)] // `Reader`'s Debug shows no bytes.
pub struct Messages<'a> {
    r: Reader<'a>,
    options: ParseOptions,
    done: bool,
    last: usize,
}

impl<'a> Messages<'a> {
    /// Messages in `payload`, parsed with `options`.
    pub const fn new(payload: &'a [u8], options: ParseOptions) -> Self {
        Self { r: Reader::new(payload), options, done: false, last: 0 }
    }

    /// The byte offset in the payload where the message returned last starts: after an
    /// error, where the failing message starts.
    pub const fn offset(&self) -> usize {
        self.last
    }
}

impl<'a> Iterator for Messages<'a> {
    type Item = Result<Message<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done || self.r.is_empty() {
            return None;
        }
        self.last = self.r.position();
        let item = Message::read(&mut self.r, self.options);
        self.done = item.is_err();
        Some(item)
    }
}

/// The readings of one SML file in one call: every message is parsed (any error is
/// returned) and the first `GetListResponse` comes back.
pub fn readout_with(payload: &[u8], options: ParseOptions) -> Result<GetListResponse<'_>> {
    let mut list = None;
    for message in Messages::new(payload, options) {
        if let (None, Body::GetListResponse(l)) = (list, message?.body) {
            list = Some(l);
        }
    }
    list.ok_or(Error::NoReadings)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::format;

    // 001-real-meter-readiness/SR-006
    #[test]
    fn debug_never_prints_a_password() {
        let open = OpenRequest {
            codepage: None,
            client_id: b"client",
            req_file_id: b"1",
            server_id: None,
            username: Some(b"user"),
            password: Some(b"secret"),
            sml_version: None,
        };
        let shown = format!("{open:?} {:?}", Body::OpenRequest(open));
        assert!(!shown.contains("secret") && !shown.contains("115, 101, 99"), "{shown}");
        assert!(shown.contains("<redacted>"));
        let get = GetListRequest {
            client_id: b"c",
            server_id: None,
            username: None,
            password: Some(b"pw"),
            list_name: None,
        };
        let shown = format!("{get:?}");
        assert!(!shown.contains("112, 119") && shown.contains("<redacted>"), "{shown}");
        let none = GetListRequest { password: None, ..get };
        assert!(format!("{none:?}").contains("password: None"));
    }

    // 002-complete-protocol/SR-003: every request kind that carries a password redacts it,
    // printed directly, inside a Body and inside a Message.
    #[test]
    fn redact_every_credential_carrying_request() {
        let pw: &[u8] = b"hunter2";
        let path = NameList::from_slice(&[b"p"]);
        let tree = Tree { name: b"n", value: None, children: None };
        let profile = GetProfileRequest {
            server_id: None,
            username: Some(b"u"),
            password: Some(pw),
            with_rawdata: None,
            begin_time: None,
            end_time: None,
            tree_path: path,
            objects: None,
            details: None,
        };
        let bodies = [
            Body::OpenRequest(OpenRequest {
                codepage: None,
                client_id: b"c",
                req_file_id: b"f",
                server_id: None,
                username: Some(b"u"),
                password: Some(pw),
                sml_version: None,
            }),
            Body::GetListRequest(GetListRequest {
                client_id: b"c",
                server_id: None,
                username: None,
                password: Some(pw),
                list_name: None,
            }),
            Body::GetProcParameterRequest(GetProcParameterRequest {
                server_id: None,
                username: None,
                password: Some(pw),
                tree_path: path,
                attribute: None,
            }),
            Body::SetProcParameterRequest(SetProcParameterRequest {
                server_id: None,
                username: None,
                password: Some(pw),
                tree_path: path,
                tree,
            }),
            Body::GetProfilePackRequest(profile),
            Body::GetProfileListRequest(profile),
        ];
        for body in bodies {
            let message = Message { transaction_id: b"t", group_no: 0, abort_on_error: 0, body };
            let shown = format!("{body:?} {message:?} {message:#?}");
            assert!(!shown.contains("hunter2") && !shown.contains("104, 117, 110"), "{shown}");
            assert!(shown.contains("<redacted>"), "{shown}");
            // Written and decoded again, the password is still redacted.
            let mut buf = [0u8; 256];
            let mut w = Writer::new(&mut buf);
            message.write(&mut w).unwrap();
            let n = w.position();
            let again = Message::read(&mut Reader::new(&buf[..n]), ParseOptions::default()).unwrap();
            assert_eq!(again, message);
            assert!(!format!("{again:?}").contains("104, 117, 110"));
        }
    }

    // 001-real-meter-readiness/SR-006: no Debug output of a parser shows payload bytes.
    #[test]
    fn debug_of_parsers_never_prints_payload_bytes() {
        let payload = b"\x76secret-password";
        let shown = format!(
            "{:?} {:?} {:?}",
            Messages::new(payload, ParseOptions::default()),
            Reader::new(payload),
            crate::Decoder::new([0u8; 8])
        );
        assert!(!shown.contains("115, 101, 99") && !shown.contains("secret"), "{shown}");
    }

    #[test]
    fn raw_parts_must_be_one_element_or_nothing_is_written() {
        let mut buf = [0u8; 64];
        for raw in [&[][..], &[0x01, 0x01], &[0x72, 0x01]] {
            let m = Message {
                transaction_id: b"t",
                group_no: 0,
                abort_on_error: 0,
                body: Body::Other { tag: 0x500, raw },
            };
            assert!(m.write(&mut Writer::new(&mut buf)).is_err(), "{raw:02x?}");
            let a =
                Attention { server_id: ServerId::new(b"s"), number: b"n", message: None, details: Some(raw) };
            let m = Message { body: Body::Attention(a), ..m };
            assert!(m.write(&mut Writer::new(&mut buf)).is_err(), "{raw:02x?}");
        }
    }

    #[test]
    fn lists_compare_by_what_they_yield() {
        let dzg_meter: &[u8] = &[0x0a, 0x01, b'D', b'Z', b'G', 0, 2, 0x82, 0x22, 0x5e];
        let entries = [ListEntry::number(Obis::POWER, Unit::W, -2, -29_912)];
        let body = Body::GetListResponse(GetListResponse {
            client_id: None,
            server_id: ServerId::new(dzg_meter),
            list_name: None,
            act_sensor_time: None,
            entries: ListEntries::from_slice(&entries),
            list_signature: None,
            act_gateway_time: None,
        });
        let mut buf = [0u8; 128];
        let mut w = Writer::new(&mut buf);
        Message { transaction_id: b"t", group_no: 0, abort_on_error: 0, body }.write(&mut w).unwrap();
        let n = w.position();
        let plain = readout_with(&buf[..n], ParseOptions::default()).unwrap();
        let fixed = readout_with(&buf[..n], ParseOptions::default().with_dzg_power(true)).unwrap();
        let off =
            readout_with(&buf[..n], ParseOptions { crc: CrcCheck::Off, ..ParseOptions::default() }).unwrap();
        // Built and decoded lists are equal; the CRC mode does not matter, the DZG rule does.
        assert_eq!(plain.entries, ListEntries::from_slice(&entries));
        assert_eq!(plain.entries, off.entries);
        assert_ne!(plain.entries, fixed.entries);
        assert_eq!(format!("{:?}", plain.entries), "Seq { len: 1, .. }");
    }

    #[test]
    fn dzg_correction_only_touches_short_negatives() {
        assert_eq!(dzg_unsigned(SmlValue::Int(0), 2), SmlValue::Int(0));
        assert_eq!(dzg_unsigned(SmlValue::Int(-29_912), 2), SmlValue::Uint(35_624));
        assert_eq!(dzg_unsigned(SmlValue::Int(-1), 1), SmlValue::Uint(255));
        assert_eq!(dzg_unsigned(SmlValue::Int(-1), 3), SmlValue::Uint(0xFF_FFFF));
        assert_eq!(dzg_unsigned(SmlValue::Int(-60_525), 4), SmlValue::Int(-60_525));
        assert_eq!(dzg_unsigned(SmlValue::Int(5), 2), SmlValue::Int(5));
        assert_eq!(dzg_unsigned(SmlValue::Uint(5), 2), SmlValue::Uint(5));
    }
}
