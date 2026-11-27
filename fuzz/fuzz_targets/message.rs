//! Arbitrary bytes straight into the message layer, CRCs off so the parser is reached.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sml_kit::{Body, CrcCheck, Messages, ParseOptions};

fuzz_target!(|data: &[u8]| {
    for m in Messages::new(data, ParseOptions { message_crc: CrcCheck::Off }).flatten() {
        if let Body::GetListResponse(list) = m.body {
            for e in list.entries.into_iter().flatten() {
                let _ = format!("{}", e.obis);
                if let Some(q) = e.quantity() {
                    let _ = format!("{q}");
                }
            }
        }
    }
});
