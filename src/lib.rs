#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
// Every byte this crate reads comes from a meter before anything about it is known, so
// the ways a decoder can abort the process are denied outright rather than reviewed.
#![deny(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::exit
)]
#![warn(clippy::pedantic)]
// A test is allowed to abort: that is what a failing assertion is.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::panic, clippy::expect_used, clippy::indexing_slicing))]
#![allow(clippy::module_name_repetitions, clippy::must_use_candidate, clippy::missing_errors_doc)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]

#[cfg(feature = "std")]
extern crate std;

pub mod crc;
mod error;
pub mod message;
mod obis;
pub mod sim;
pub mod tl;
pub mod transport;
mod value;

pub use crc::CrcCheck;
pub use error::{Error, Result};
pub use message::{
    Attention, Body, CloseResponse, GetListResponse, ListEntries, ListEntry, Message, Messages, OpenResponse,
    ParseOptions,
};
pub use obis::Obis;
pub use tl::{Kind, Reader, Writer};
pub use transport::{Decoder, encode_frame};
pub use value::{Quantity, SmlValue, Time, Unit};

/// Parse every SML message in one unescaped transport payload (one SML file), with the
/// default, strict options.
///
/// The payload is what [`Decoder`] hands out for each frame.
pub fn messages(payload: &[u8]) -> Messages<'_> {
    Messages::new(payload, ParseOptions::default())
}
