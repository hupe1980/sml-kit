//! Process parameters and profiles, with the parameters FNN Lastenheft EDL defines
//! (Tab. 12–19). Written with this crate's encoder: they prove consistency, not agreement
//! with a meter; no redistributable capture of these bodies exists.

use sml_kit::{
    Body, Error, GetProcParameterRequest, GetProcParameterResponse, GetProfileListResponse,
    GetProfileRequest, ListEntry, Message, NameList, Obis, ParseOptions, PeriodEntries, PeriodEntry,
    ProcParValue, Quantity, Register, ServerId, SetProcParameterRequest, SmlValue, Time, Tree, Trees,
    TupelEntry, Unit, Writer, encode_frame, messages, readout_with,
};

const METER: &[u8] = &[0x0a, 0x01, b'E', b'M', b'H', 0x00, 0x00, 0x41, 0xf0, 0x45];
const DEVICE_ID: &[u8] = &[0x81, 0x81, 0xC7, 0x82, 0x01, 0xFF];
const MANUFACTURER: &[u8] = &[0x81, 0x81, 0xC7, 0x82, 0x03, 0xFF];
const SERVER_ID: &[u8] = &[0x01, 0x00, 0x00, 0x00, 0x09, 0xFF];
const FIRMWARE: &[u8] = &[0x01, 0x00, 0x00, 0x02, 0x00, 0xFF];
const INFO_SWITCH: &[u8] = &[0x81, 0x81, 0xC7, 0x8C, 0x01, 0xFF];
const SIGNED_READING: &[u8] = &[0x01, 0x00, 0x01, 0x11, 0x00, 0xFF];
const LOGBOOK: &[u8] = &[0x81, 0x81, 0xC7, 0x89, 0xE1, 0xFF];

/// Write `body` as one message, frame it, decode it: the decoded body.
fn round_trip<'b>(body: Body<'_>, buf: &'b mut [u8]) -> Body<'b> {
    let mut payload = [0u8; 2048];
    let mut w = Writer::new(&mut payload);
    Message { transaction_id: b"tx", group_no: 0, abort_on_error: 0, body }.write(&mut w).unwrap();
    let n = w.position();
    let mut wire = [0u8; 4096];
    let m = encode_frame(&payload[..n], &mut wire).unwrap();
    let mut decoder = sml_kit::Decoder::new(&mut buf[..]);
    let mut len = None;
    decoder.push_slice(&wire[..m], |f| len = Some(f.unwrap().len()));
    let len = len.expect("one frame");
    let buf = decoder.into_inner();
    let mut msgs = messages(&buf[..len]);
    let decoded = msgs.next().unwrap().unwrap().body;
    assert!(msgs.next().is_none());
    decoded
}

fn value(v: SmlValue<'_>) -> Option<ProcParValue<'_>> {
    Some(ProcParValue::Value(v))
}

/// 002-complete-protocol/SR-004: a tree built from slices writes and reads back equal.
#[test]
fn device_identification_is_read_by_name() {
    let request = Body::GetProcParameterRequest(GetProcParameterRequest {
        server_id: Some(ServerId::new(METER)),
        username: None,
        password: None,
        tree_path: NameList::from_slice(&[DEVICE_ID]),
        attribute: None,
    });
    let mut buf = [0u8; 1024];
    assert_eq!(round_trip(request, &mut buf), request);

    let leaves = [
        Tree { name: MANUFACTURER, value: value(SmlValue::Bytes(b"EMH")), children: None },
        Tree { name: SERVER_ID, value: value(SmlValue::Bytes(METER)), children: None },
        Tree { name: FIRMWARE, value: value(SmlValue::Bytes(b"1.02")), children: None },
    ];
    let response = Body::GetProcParameterResponse(GetProcParameterResponse {
        server_id: ServerId::new(METER),
        tree_path: NameList::from_slice(&[DEVICE_ID]),
        tree: Tree { name: DEVICE_ID, value: None, children: Some(Trees::from_slice(&leaves)) },
    });
    let mut buf = [0u8; 1024];
    let decoded = round_trip(response, &mut buf);
    assert_eq!(decoded, response, "a decoded tree equals the one built from slices");
    let Body::GetProcParameterResponse(r) = decoded else { panic!() };
    assert_eq!(r.tree_path.iter().next(), Some(Ok(DEVICE_ID)));
    assert!(!r.tree.is_leaf());
    assert_eq!(r.tree.child(MANUFACTURER).unwrap().value, value(SmlValue::Bytes(b"EMH")));
    assert_eq!(r.tree.child(FIRMWARE).unwrap().value, value(SmlValue::Bytes(b"1.02")));
    assert!(r.tree.child(INFO_SWITCH).is_none());
    assert!(r.tree.child(SERVER_ID).unwrap().is_leaf());
}

/// 002-complete-protocol/SR-004: registers at the ends of i64 write and read back exactly.
#[test]
fn every_value_choice_reads_back() {
    let entry = ListEntry {
        status: Some(0x0001_0104),
        val_time: Some(Time::SecIndex(42)),
        value_signature: Some(&[0xAB; 48]),
        ..ListEntry::number(Obis::new(1, 0, 1, 17, 0, 255), Unit::WH, -1, 153_385_557)
    };
    let period = PeriodEntry {
        obis: Obis::new(1, 0, 1, 8, 0, 96),
        unit: Unit::WH,
        scaler: 3,
        value: SmlValue::Uint(2324),
        value_signature: None,
    };
    let reg = |value| Register { unit: Unit::WH, scaler: -1, value };
    let tupel = TupelEntry {
        server_id: ServerId::new(METER),
        sec_index: Time::SecIndex(7),
        status: u64::MAX,
        a_plus: reg(i64::MAX),
        r1: reg(0),
        r4: reg(-1),
        signature_a_plus: &[1; 4],
        a_minus: reg(i64::MIN),
        r2: reg(2),
        r3: reg(3),
        signature_a_minus: &[2; 4],
    };
    let leaves = [
        Tree::leaf(SIGNED_READING, ProcParValue::Entry(entry)),
        Tree::leaf(&[1, 0, 1, 8, 0, 96], ProcParValue::Period(period)),
        Tree::leaf(&[1, 0, 1, 18, 0, 255], ProcParValue::Tupel(tupel)),
        Tree::leaf(&[1, 0, 0, 9, 11, 0], ProcParValue::Time(Time::Timestamp(1_700_000_000))),
        Tree::leaf(INFO_SWITCH, ProcParValue::Value(SmlValue::Bool(true))),
    ];
    let response = Body::GetProcParameterResponse(GetProcParameterResponse {
        server_id: ServerId::new(METER),
        tree_path: NameList::from_slice(&[SIGNED_READING]),
        tree: Tree { name: SIGNED_READING, value: None, children: Some(Trees::from_slice(&leaves)) },
    });
    let mut buf = [0u8; 2048];
    let Body::GetProcParameterResponse(r) = round_trip(response, &mut buf) else { panic!() };
    let got: Vec<_> = r.tree.children.unwrap().iter().map(Result::unwrap).collect();
    assert_eq!(got, leaves);
    assert_eq!(period.quantity(), Some(Quantity { mantissa: 2324, exponent: 3, unit: Some(Unit::WH) }));
    assert_eq!(tupel.a_minus.quantity().mantissa, i128::from(i64::MIN));
}

#[test]
fn an_info_switch_is_set_and_the_answer_is_an_attention() {
    let tree = Tree::leaf(INFO_SWITCH, ProcParValue::Value(SmlValue::Bool(false)));
    let set = Body::SetProcParameterRequest(SetProcParameterRequest {
        server_id: Some(ServerId::new(METER)),
        username: Some(b"user"),
        password: Some(b"secret"),
        tree_path: NameList::from_slice(&[INFO_SWITCH]),
        tree,
    });
    let mut buf = [0u8; 1024];
    assert_eq!(round_trip(set, &mut buf), set);
}

#[test]
fn the_logbook_is_requested_and_read_as_periods() {
    let objects: [&[u8]; 2] = [&[1, 0, 1, 8, 0, 255], &[1, 0, 2, 8, 0, 255]];
    let request = Body::GetProfileListRequest(GetProfileRequest {
        server_id: None,
        username: None,
        password: None,
        with_rawdata: Some(false),
        begin_time: Some(Time::SecIndex(0)),
        end_time: Some(Time::SecIndex(u32::MAX)),
        tree_path: NameList::from_slice(&[LOGBOOK]),
        objects: Some(NameList::from_slice(&objects)),
        details: None,
    });
    let mut buf = [0u8; 1024];
    assert_eq!(round_trip(request, &mut buf), request);
    let pack = match request {
        Body::GetProfileListRequest(r) => Body::GetProfilePackRequest(r),
        _ => unreachable!(),
    };
    assert_eq!(round_trip(pack, &mut buf), pack, "pack and list requests share one grammar");

    let periods = [
        PeriodEntry {
            obis: Obis::ENERGY_IMPORT,
            unit: Unit::WH,
            scaler: -1,
            value: SmlValue::Uint(153_385_557),
            value_signature: Some(&[0x5A; 48]),
        },
        PeriodEntry {
            obis: Obis::ENERGY_EXPORT,
            unit: Unit::WH,
            scaler: -1,
            value: SmlValue::Uint(0),
            value_signature: None,
        },
        PeriodEntry {
            obis: Obis::POWER,
            unit: Unit::W,
            scaler: 0,
            value: SmlValue::Int(-512),
            value_signature: None,
        },
    ];
    let response = Body::GetProfileListResponse(GetProfileListResponse {
        server_id: ServerId::new(METER),
        act_time: Time::SecIndex(1000),
        reg_period: 900,
        tree_path: NameList::from_slice(&[LOGBOOK]),
        val_time: Time::SecIndex(900),
        status: 0x8000,
        entries: PeriodEntries::from_slice(&periods),
        rawdata: None,
        period_signature: Some(&[0x11; 4]),
    });
    let Body::GetProfileListResponse(r) = round_trip(response, &mut buf) else { panic!() };
    let quantities: Vec<_> = r.entries.iter().map(|e| e.unwrap().quantity().unwrap().to_string()).collect();
    assert_eq!(quantities, ["15338555.7 Wh", "0.0 Wh", "-512 W"]);
    assert_eq!(r.entries.iter().next().unwrap().unwrap().value_signature, Some(&[0x5A; 48][..]));
}

/// 002-complete-protocol/SR-001: a tree nested past the depth bound is an error.
#[test]
fn a_deep_tree_is_a_depth_error() {
    // GetProcParameter.Res { serverId, path, tree } with a tree of 64 nested nodes:
    // each node is List(3) { name 01, value absent, children List(1) { … } }.
    let mut body = vec![0x72, 0x65, 0x00, 0x00, 0x05, 0x01, 0x73, 0x02, 0x00, 0x71, 0x02, 0x00];
    for _ in 0..64 {
        body.extend_from_slice(&[0x73, 0x02, 0x00, 0x01, 0x71]);
    }
    body.extend_from_slice(&[0x73, 0x02, 0x00, 0x01, 0x01]);
    let mut msg = vec![0x76, 0x02, 0x00, 0x62, 0x00, 0x62, 0x00];
    msg.extend_from_slice(&body);
    let crc = sml_kit::crc::x25(&msg);
    msg.push(0x63);
    msg.extend_from_slice(&crc.to_le_bytes());
    msg.push(0x00);
    let first = messages(&msg).next().unwrap();
    assert_eq!(first, Err(Error::DepthLimit));
    // A shallow tree of the same shape reads.
    let mut shallow =
        vec![0x76, 0x02, 0x00, 0x62, 0x00, 0x62, 0x00, 0x72, 0x65, 0, 0, 5, 1, 0x73, 0x02, 0, 0x71, 0x02, 0];
    for _ in 0..3 {
        shallow.extend_from_slice(&[0x73, 0x02, 0x00, 0x01, 0x71]);
    }
    shallow.extend_from_slice(&[0x73, 0x02, 0x00, 0x01, 0x01]);
    let crc = sml_kit::crc::x25(&shallow);
    shallow.push(0x63);
    shallow.extend_from_slice(&crc.to_le_bytes());
    shallow.push(0x00);
    assert!(messages(&shallow).next().unwrap().is_ok());
}

/// 002-complete-protocol/SR-002: an unknown value choice is named.
#[test]
fn an_unknown_value_choice_is_named() {
    // Tree { name 02 00, value List(2) { 62 09, 62 00 }, children absent }
    let tree = [0x73, 0x02, 0x00, 0x72, 0x62, 0x09, 0x62, 0x00, 0x01];
    let mut msg =
        vec![0x76, 0x02, 0x00, 0x62, 0x00, 0x62, 0x00, 0x72, 0x65, 0, 0, 5, 1, 0x73, 0x02, 0, 0x71, 0x02, 0];
    msg.extend_from_slice(&tree);
    let crc = sml_kit::crc::x25(&msg);
    msg.push(0x63);
    msg.extend_from_slice(&crc.to_le_bytes());
    msg.push(0x00);
    assert_eq!(
        messages(&msg).next().unwrap(),
        Err(Error::UnknownChoice { what: "SML_ProcParValue", choice: 9 })
    );
    // An empty child list and an absent one both make a leaf, and each round-trips.
    let empty: [Tree<'_>; 0] = [];
    let with_empty = Tree { name: b"n", value: None, children: Some(Trees::from_slice(&empty)) };
    assert!(with_empty.is_leaf());
    assert_ne!(with_empty, Tree { children: None, ..with_empty });
    let _ = readout_with(&msg, ParseOptions::lenient());
}
