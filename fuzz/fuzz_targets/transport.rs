//! Arbitrary bytes into the transport decoder (strict and lenient CRC), every frame
//! into the message layer.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sml_kit::{Body, CrcCheck, Decoder, Messages, ParseOptions};

fuzz_target!(|data: &[u8]| {
    for crc in [CrcCheck::Off, CrcCheck::Lenient] {
        let mut decoder = Decoder::new([0u8; 2048]).with_crc_check(crc);
        decoder.push_slice(data, |frame| {
            if let Ok(frame) = frame {
                let options = ParseOptions { crc: CrcCheck::Off, ..ParseOptions::lenient() };
                for m in Messages::new(frame, options).flatten() {
                    if let Body::GetListResponse(list) = m.body {
                        for e in list.entries.into_iter().flatten() {
                            let _ = e.quantity().map(|q| q.to_scale(-3));
                        }
                    }
                }
            }
        });
    }
});
