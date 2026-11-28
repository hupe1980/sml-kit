//! Arbitrary text into the OBIS parser; a parsed code must display and parse back.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sml_kit::Obis;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(obis) = text.parse::<Obis>() {
            assert_eq!(obis.to_string().parse::<Obis>(), Ok(obis));
        }
    }
});
