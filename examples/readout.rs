//! A simulated meter telegram, framed for transport, decoded byte by byte and printed.
//!
//! `cargo run --example readout`
//!
//! The telegram comes from `sml_kit::sim`, not from a real meter. For a capture from a
//! real meter, use the `decode` example.

use sml_kit::sim::{Reading, Telegram};
use sml_kit::{Body, Decoder, Obis, Unit, encode_frame, messages};

fn main() -> Result<(), sml_kit::Error> {
    // What a basic meter pushes on its optical interface, roughly every second.
    let readings = [
        Reading::Bytes { obis: Obis::MANUFACTURER, value: b"SIM" },
        Reading::Bytes { obis: Obis::DEVICE_ID, value: &[0x0A, 0x01, 0x53, 0x49, 0x4D, 0, 0, 0, 0, 1] },
        Reading::Number { obis: Obis::ENERGY_IMPORT, unit: Unit::WH, scaler: -1, value: 123_456_789 },
        Reading::Number { obis: Obis::ENERGY_EXPORT, unit: Unit::WH, scaler: -1, value: 4_200 },
        Reading::Number { obis: Obis::POWER, unit: Unit::W, scaler: 0, value: 1_337 },
    ];
    let telegram = Telegram {
        server_id: &[0x0A, 0x01, 0x53, 0x49, 0x4D, 0, 0, 0, 0, 1],
        file_id: b"F1",
        readings: &readings,
    };

    let mut payload = [0u8; 512];
    let len = telegram.write(&mut payload)?;
    let mut wire = [0u8; 600];
    let wire_len = encode_frame(&payload[..len], &mut wire)?;
    println!("{wire_len} bytes on the wire");

    // The receiving side: bytes in, verified frames out.
    let mut buf = [0u8; 1024];
    let mut decoder = Decoder::new(&mut buf);
    let mut result = Ok(());
    decoder.push_slice(&wire[..wire_len], |frame| {
        let frame = match frame {
            Ok(f) => f,
            Err(e) => {
                result = Err(e);
                return;
            }
        };
        for message in messages(frame) {
            match message {
                Ok(m) => {
                    if let Body::GetListResponse(list) = m.body {
                        for entry in list.entries {
                            match entry {
                                Ok(e) => match e.quantity() {
                                    Some(q) => println!("{:<24} {q}", e.obis.to_string()),
                                    None => println!("{:<24} {:02x?}", e.obis.to_string(), e.value),
                                },
                                Err(err) => result = Err(err),
                            }
                        }
                    }
                }
                Err(err) => result = Err(err),
            }
        }
    });
    result
}
