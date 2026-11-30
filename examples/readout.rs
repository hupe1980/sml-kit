//! A simulated meter telegram, framed for transport, decoded byte by byte and printed.
//!
//! `cargo run --example readout`
//!
//! The telegram comes from `sml_kit::sim`, not from a real meter. For a capture from a
//! real meter, use the `decode` example.

use sml_kit::sim::Telegram;
use sml_kit::{Decoder, ListEntry, Obis, Unit, encode_frame, readout};

fn main() -> Result<(), sml_kit::Error> {
    // What a basic meter pushes on its optical interface, roughly every second.
    let entries = [
        ListEntry::bytes(Obis::MANUFACTURER, b"SIM"),
        ListEntry::bytes(Obis::DEVICE_ID, &[0x0A, 0x01, 0x53, 0x49, 0x4D, 0, 0, 0, 0, 1]),
        ListEntry::unsigned(Obis::ENERGY_IMPORT, Unit::WH, -1, 123_456_789),
        ListEntry::unsigned(Obis::ENERGY_EXPORT, Unit::WH, -1, 4_200),
        ListEntry::number(Obis::POWER, Unit::W, 0, 1_337),
    ];
    let telegram = Telegram {
        server_id: &[0x0A, 0x01, 0x53, 0x49, 0x4D, 0, 0, 0, 0, 1],
        file_id: b"F1",
        entries: &entries,
    };

    let mut payload = [0u8; 512];
    let len = telegram.write(&mut payload)?;
    let mut wire = [0u8; 600];
    let wire_len = encode_frame(&payload[..len], &mut wire)?;
    println!("{wire_len} bytes on the wire");

    // The receiving side: bytes in, verified frames out, readings in one call.
    let mut decoder = Decoder::new([0u8; 1024]);
    let mut result = Ok(());
    decoder.push_slice(&wire[..wire_len], |frame| {
        let list = match frame.and_then(readout) {
            Ok(list) => list,
            Err(e) => return result = Err(e),
        };
        println!("meter {}", list.server_id);
        for entry in list.entries {
            match entry {
                Ok(e) => match e.quantity() {
                    Some(q) => println!("{:<24} {q}", e.obis.to_string()),
                    None => println!("{:<24} {:02x?}", e.obis.to_string(), e.value),
                },
                Err(err) => result = Err(err),
            }
        }
    });
    result
}
