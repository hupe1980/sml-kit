//! End to end: a simulated telegram, framed, decoded byte by byte, parsed and checked.
//!
//! These tests prove the crate agrees with itself. Agreement with real meters is the
//! job of the capture corpus (`tests/corpus.rs`), which these tests do not replace.

use sml_kit::sim::Telegram;
use sml_kit::{Body, CrcCheck, Decoder, Error, ListEntry, Obis, ParseOptions, Unit, encode_frame, messages};

const SERVER: &[u8] = &[0x0A, 0x01, 0x45, 0x4D, 0x48, 0, 0, 0x12, 0x34, 0x56];

fn readings() -> [ListEntry<'static>; 4] {
    [
        ListEntry::bytes(Obis::DEVICE_ID, SERVER),
        ListEntry::unsigned(Obis::ENERGY_IMPORT, Unit::WH, -1, 123_456_789),
        ListEntry::number(Obis::ENERGY_EXPORT, Unit::WH, -1, 0),
        ListEntry::number(Obis::POWER, Unit::W, 0, -512),
    ]
}

fn wire() -> Vec<u8> {
    let r = readings();
    let t = Telegram { server_id: SERVER, file_id: b"ABC", entries: &r };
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
    let t = Telegram { server_id: SERVER, file_id: b"ABC", entries: &r };
    let mut payload = [0u8; 512];
    let n = t.write(&mut payload).unwrap();
    // Flip a bit inside the first message's server ID. The transport CRC is recomputed
    // by encode_frame, so only the message CRC can notice.
    let pos = payload[..n].windows(SERVER.len()).position(|w| w == SERVER).unwrap();
    payload[pos + 3] ^= 0x01;
    let first = messages(&payload[..n]).next().unwrap();
    assert!(matches!(first, Err(Error::MessageCrc { .. })));

    let off = ParseOptions { crc: CrcCheck::Off, ..ParseOptions::default() };
    assert!(sml_kit::Messages::new(&payload[..n], off).all(|m| m.is_ok()));
}

#[test]
fn every_truncation_is_an_error_never_a_panic() {
    let r = readings();
    let t = Telegram { server_id: SERVER, file_id: b"ABC", entries: &r };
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
            for m in
                sml_kit::Messages::new(&frame, ParseOptions { crc: CrcCheck::Off, ..ParseOptions::default() })
                    .flatten()
            {
                if let Body::GetListResponse(l) = m.body {
                    l.entries.into_iter().for_each(drop);
                }
            }
        }
    }
}

/// 001-real-meter-readiness/SR-001: every truncation of a file that uses every new body,
/// a time-valued entry, a bare time and a DZG power value is an error or a value under
/// every option set, never a panic.
#[test]
fn every_truncation_of_every_new_path_is_an_error_never_a_panic() {
    use sml_kit::{CloseRequest, GetListRequest, OpenRequest, ServerId, Writer, readout_with};
    let dzg: &[u8] = &[0x0a, 0x01, b'D', b'Z', b'G', 0, 2, 0x82, 0x22, 0x5e];
    let mut payload = [0u8; 1024];
    let mut w = Writer::new(&mut payload);
    let bodies = [
        Body::OpenRequest(OpenRequest {
            codepage: None,
            client_id: b"c",
            req_file_id: b"f",
            server_id: Some(ServerId::new(dzg)),
            username: Some(b"u"),
            password: Some(b"p"),
            sml_version: Some(1),
        }),
        Body::GetListRequest(GetListRequest {
            client_id: b"c",
            server_id: None,
            username: None,
            password: None,
            list_name: None,
        }),
        Body::CloseRequest(CloseRequest { global_signature: None }),
    ];
    for body in bodies {
        Message { transaction_id: b"t", group_no: 0, abort_on_error: 0, body }.write(&mut w).unwrap();
    }
    let start = w.position();
    let time_value = sml_kit::ListEntry {
        obis: Obis::new(1, 0, 0, 9, 2, 255),
        status: Some(0x1c_0104),
        val_time: Some(sml_kit::Time::SecIndex(5)),
        unit: None,
        scaler: None,
        value: sml_kit::SmlValue::Time(sml_kit::Time::Timestamp(7)),
        value_signature: None,
    };
    let power = sml_kit::ListEntry {
        obis: Obis::POWER,
        unit: Some(Unit::W),
        scaler: Some(-2),
        value: sml_kit::SmlValue::Int(-29_912),
        ..time_value
    };
    let entries = [time_value, power];
    let t = Telegram { server_id: dzg, file_id: b"F", entries: &entries };
    let n = start + t.write(&mut payload[start..]).unwrap();
    let off = ParseOptions { crc: CrcCheck::Off, ..ParseOptions::default() };
    for options in [ParseOptions::default(), ParseOptions::lenient(), off.with_dzg_power(true)] {
        assert!(sml_kit::Messages::new(&payload[..n], options).all(|m| m.is_ok()));
        for cut in 0..n {
            let _ = readout_with(&payload[..cut], options);
            for m in sml_kit::Messages::new(&payload[..cut], options).flatten() {
                if let Body::GetListResponse(l) = m.body {
                    l.entries.into_iter().for_each(drop);
                }
            }
        }
    }
}

/// 002-complete-protocol/SR-002: every truncation of a file holding every parameter and
/// profile body, with every value choice, is an error or a value, never a panic.
#[test]
fn every_truncation_of_every_parameter_and_profile_body_is_an_error_never_a_panic() {
    use sml_kit::{
        GetProcParameterRequest, GetProcParameterResponse, GetProfileListResponse, GetProfileRequest,
        NameList, PeriodEntries, PeriodEntry, ProcParValue, Register, ServerId, SetProcParameterRequest,
        SmlValue, Time, Tree, Trees, TupelEntry, Writer,
    };
    let id = ServerId::new(SERVER);
    let path = NameList::from_slice(&[&[0x81, 0x81, 0xC7, 0x82, 0x01, 0xFF]]);
    let period = PeriodEntry {
        obis: Obis::POWER,
        unit: Unit::W,
        scaler: 0,
        value: SmlValue::Int(-5),
        value_signature: None,
    };
    let reg = Register { unit: Unit::WH, scaler: -1, value: 1 };
    let tupel = TupelEntry {
        server_id: id,
        sec_index: sml_kit::Time::SecIndex(1),
        status: 0,
        a_plus: reg,
        r1: reg,
        r4: reg,
        signature_a_plus: b"s",
        a_minus: reg,
        r2: reg,
        r3: reg,
        signature_a_minus: b"s",
    };
    let leaves = [
        Tree::leaf(b"v", ProcParValue::Value(SmlValue::Time(Time::Timestamp(3)))),
        Tree::leaf(b"p", ProcParValue::Period(period)),
        Tree::leaf(b"t", ProcParValue::Tupel(tupel)),
        Tree::leaf(b"m", ProcParValue::Time(Time::SecIndex(9))),
        Tree::leaf(b"e", ProcParValue::Entry(ListEntry::number(Obis::POWER, Unit::W, 0, 1))),
    ];
    let tree = Tree { name: b"root", value: None, children: Some(Trees::from_slice(&leaves)) };
    let periods = [period, period];
    let profile = GetProfileRequest {
        server_id: Some(id),
        username: Some(b"u"),
        password: Some(b"p"),
        with_rawdata: Some(true),
        begin_time: Some(Time::SecIndex(0)),
        end_time: None,
        tree_path: path,
        objects: Some(path),
        details: Some(tree),
    };
    let bodies = [
        Body::GetProcParameterRequest(GetProcParameterRequest {
            server_id: Some(id),
            username: None,
            password: Some(b"p"),
            tree_path: path,
            attribute: Some(b"a"),
        }),
        Body::GetProcParameterResponse(GetProcParameterResponse { server_id: id, tree_path: path, tree }),
        Body::SetProcParameterRequest(SetProcParameterRequest {
            server_id: None,
            username: None,
            password: None,
            tree_path: path,
            tree,
        }),
        Body::GetProfilePackRequest(profile),
        Body::GetProfileListRequest(profile),
        Body::GetProfileListResponse(GetProfileListResponse {
            server_id: id,
            act_time: Time::SecIndex(1),
            reg_period: 900,
            tree_path: path,
            val_time: Time::SecIndex(2),
            status: 1,
            entries: PeriodEntries::from_slice(&periods),
            rawdata: Some(b"raw"),
            period_signature: None,
        }),
    ];
    let mut payload = [0u8; 4096];
    let mut w = Writer::new(&mut payload);
    for body in bodies {
        Message { transaction_id: b"t", group_no: 0, abort_on_error: 0, body }.write(&mut w).unwrap();
    }
    let n = w.position();
    let walk = |m: Message<'_>| match m.body {
        Body::GetProcParameterResponse(r) => {
            fn visit(t: Tree<'_>) {
                for c in t.children.into_iter().flatten().flatten() {
                    visit(c);
                }
            }
            visit(r.tree);
        }
        Body::GetProfileListResponse(r) => r.entries.into_iter().for_each(drop),
        _ => {}
    };
    let off = ParseOptions { crc: CrcCheck::Off, ..ParseOptions::default() };
    for options in [ParseOptions::default(), ParseOptions::lenient(), off] {
        assert_eq!(
            sml_kit::Messages::new(&payload[..n], options).filter(Result::is_ok).count(),
            bodies.len()
        );
        for cut in 0..n {
            sml_kit::Messages::new(&payload[..cut], options).flatten().for_each(walk);
        }
    }
}
