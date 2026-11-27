//! Arbitrary bytes into the transport decoder, every frame into the message layer.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sml_kit::{Body, CrcCheck, Decoder, Messages, ParseOptions};

fuzz_target!(|data: &[u8]| {
    let mut buf = [0u8; 2048];
    let mut decoder = Decoder::new(&mut buf).with_crc_check(CrcCheck::Off);
    decoder.push_slice(data, |frame| {
        if let Ok(frame) = frame {
            for m in Messages::new(frame, ParseOptions { message_crc: CrcCheck::Off }).flatten() {
                if let Body::GetListResponse(list) = m.body {
                    for e in list.entries.into_iter().flatten() {
                        let _ = e.quantity().map(|q| q.to_scale(-3));
                    }
                }
            }
        }
    });
});
