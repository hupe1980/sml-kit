//! End to end: a simulated telegram, framed, decoded byte by byte, parsed and checked.
//!
//! These tests prove the crate agrees with itself. Agreement with real meters is the
//! job of the capture corpus (ROADMAP M1), which these tests do not replace.

use sml_kit::sim::{Reading, Telegram};
use sml_kit::{Body, CrcCheck, Decoder, Error, Obis, ParseOptions, Unit, encode_frame, messages};

const SERVER: &[u8] = &[0x0A, 0x01, 0x45, 0x4D, 0x48, 0, 0, 0x12, 0x34, 0x56];

fn readings() -> [Reading<'static>; 4] {
    [
        Reading::Bytes { obis: Obis::DEVICE_ID, value: SERVER },
        Reading::Number { obis: Obis::ENERGY_IMPORT, unit: Unit::WH, scaler: -1, value: 123_456_789 },
        Reading::Number { obis: Obis::ENERGY_EXPORT, unit: Unit::WH, scaler: -1, value: 0 },
        Reading::Number { obis: Obis::POWER, unit: Unit::W, scaler: 0, value: -512 },
    ]
}

fn wire() -> Vec<u8> {
    let r = readings();
    let t = Telegram { server_id: SERVER, file_id: b"ABC", readings: &r };
    let mut payload = [0u8; 512];
    let n = t.write(&mut payload).unwrap();
    let mut out = vec![0u8; 600];
    let m = encode_frame(&payload[..n], &mut out).unwrap();
    out.truncate(m);
    out
}

fn decode(wire: &[u8]) -> Vec<Result<Vec<u8>, Error>> {
    let mut buf = [0u8; 1024];
    let mut d = Decoder::new(&mut buf);
    let mut frames = Vec::new();
    d.push_slice(wire, |f| frames.push(f.map(<[u8]>::to_vec)));
    frames
}

#[test]
fn a_telegram_reads_back_exactly() {
    let frames = decode(&wire());
    assert_eq!(frames.len(), 1);
    let frame = frames[0].as_ref().unwrap();

    let msgs: Vec<_> = messages(frame).collect::<Result<_, _>>().unwrap();
    assert_eq!(msgs.len(), 3);
    assert!(matches!(msgs[0].body, Body::OpenResponse(o) if o.server_id == SERVER));
    assert!(matches!(msgs[2].body, Body::CloseResponse(_)));

    let Body::GetListResponse(list) = msgs[1].body else { panic!("second message is not a GetListResponse") };
    assert_eq!(list.server_id, SERVER);
    assert_eq!(list.entries.len(), 4);

    let energy = list.get(Obis::ENERGY_IMPORT).unwrap().quantity().unwrap();
    assert_eq!(energy.to_string(), "12345678.9 Wh");
    assert_eq!(energy.to_scale(-3), Some(12_345_678_900));

    let power = list.get(Obis::POWER).unwrap().quantity().unwrap();
    assert_eq!(power.to_string(), "-512 W");

    let id = list.get(Obis::DEVICE_ID).unwrap();
    assert_eq!(id.quantity(), None);
    assert_eq!(id.value, sml_kit::SmlValue::Bytes(SERVER));
}

#[test]
fn two_telegrams_back_to_back_with_noise_between() {
    let one = wire();
    let mut stream = vec![0x00, 0xFF, 0x1B];
    stream.extend_from_slice(&one);
    stream.extend_from_slice(&[0x1B, 0x1B, 0x00]);
    stream.extend_from_slice(&one);
    let frames = decode(&stream);
    assert_eq!(frames.len(), 2);
    assert!(frames.iter().all(Result::is_ok));
}

#[test]
fn a_corrupted_message_crc_is_caught_by_the_message_layer() {
    let r = readings();
    let t = Telegram { server_id: SERVER, file_id: b"ABC", readings: &r };
    let mut payload = [0u8; 512];
    let n = t.write(&mut payload).unwrap();
    // Flip a bit inside the first message's server ID. The transport CRC is recomputed
    // by encode_frame, so only the message CRC can notice.
    let pos = payload[..n].windows(SERVER.len()).position(|w| w == SERVER).unwrap();
    payload[pos + 3] ^= 0x01;
    let first = messages(&payload[..n]).next().unwrap();
    assert!(matches!(first, Err(Error::MessageCrc { .. })));

    let off = ParseOptions { message_crc: CrcCheck::Off };
    assert!(sml_kit::Messages::new(&payload[..n], off).all(|m| m.is_ok()));
}

#[test]
fn every_truncation_is_an_error_never_a_panic() {
    let r = readings();
    let t = Telegram { server_id: SERVER, file_id: b"ABC", readings: &r };
    let mut payload = [0u8; 512];
    let n = t.write(&mut payload).unwrap();
    for cut in 0..n {
        for m in messages(&payload[..cut]) {
            if let Ok(Message { body: Body::GetListResponse(l), .. }) = m {
                for e in l.entries {
                    let _ = e;
                }
            }
        }
    }
}

use sml_kit::Message;

#[test]
fn pseudo_random_bytes_never_panic() {
    // A tiny deterministic generator, so the test needs no dependency. The fuzz targets
    // do this properly; this keeps the property in `cargo test`.
    let mut x: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let base = wire();
    for _ in 0..2_000 {
        let mut input = base.clone();
        for _ in 0..(next() % 6) {
            let i = (next() as usize) % input.len();
            input[i] = next() as u8;
        }
        for frame in decode(&input).into_iter().flatten() {
            for m in messages(&frame).flatten() {
                if let Body::GetListResponse(l) = m.body {
                    l.entries.into_iter().for_each(drop);
                }
            }
            for m in sml_kit::Messages::new(&frame, ParseOptions { message_crc: CrcCheck::Off }).flatten() {
                if let Body::GetListResponse(l) = m.body {
                    l.entries.into_iter().for_each(drop);
                }
            }
        }
    }
}
