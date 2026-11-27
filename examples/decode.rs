//! Decode a capture from a real meter: hex on stdin, readings out.
//!
//! ```text
//! xxd -p capture.bin | cargo run --example decode
//! cargo run --example decode -- --lenient < capture.hex
//! ```
//!
//! Whitespace in the hex is ignored. `--lenient` accepts CRCs in either byte order,
//! for meters that disagree with this crate's assumption (decision D-003). If a real
//! meter only decodes with `--lenient`, please open an issue with the capture.

use std::io::Read;

use sml_kit::{Body, CrcCheck, Decoder, Messages, ParseOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let lenient = std::env::args().any(|a| a == "--lenient");
    let check = if lenient { CrcCheck::Lenient } else { CrcCheck::Strict };

    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    let hex: String = text.chars().filter(char::is_ascii_hexdigit).collect();
    let bytes = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
        .collect::<Result<Vec<u8>, _>>()?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut decoder = Decoder::new(&mut buf).with_crc_check(check);
    let mut frames = 0;
    decoder.push_slice(&bytes, |frame| match frame {
        Err(e) => eprintln!("frame error: {e}"),
        Ok(frame) => {
            frames += 1;
            println!("── frame {frames}: {} bytes", frame.len());
            for message in Messages::new(frame, ParseOptions { message_crc: check }) {
                match message {
                    Err(e) => eprintln!("   message error: {e}"),
                    Ok(m) => match m.body {
                        Body::GetListResponse(list) => {
                            for entry in list.entries {
                                match entry {
                                    Ok(e) => match e.quantity() {
                                        Some(q) => println!("   {:<24} {q}", e.obis.to_string()),
                                        None => println!("   {:<24} {:02x?}", e.obis.to_string(), e.value),
                                    },
                                    Err(err) => eprintln!("   entry error: {err}"),
                                }
                            }
                        }
                        other => println!("   {}", describe(&other)),
                    },
                }
            }
        }
    });
    if frames == 0 {
        eprintln!("no complete frame found");
    }
    Ok(())
}

fn describe(body: &Body<'_>) -> String {
    match body {
        Body::OpenResponse(o) => format!("OpenResponse   server {:02x?}", o.server_id),
        Body::CloseResponse(_) => "CloseResponse".to_owned(),
        Body::Attention(a) => format!("Attention      {:02x?}", a.number),
        Body::Other { tag, raw } => format!("body 0x{tag:08x} ({} bytes, not typed yet)", raw.len()),
        _ => "body".to_owned(),
    }
}
