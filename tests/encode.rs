//! Writing messages: what an LMN client sends, framed, decodes back to the same values.
//!
//! A round trip proves the encoder and decoder agree with each other, nothing more;
//! the corpus test re-writes real captures for the other half of the argument.

use sml_kit::{
    Attention, Body, CloseRequest, Decoder, GetListRequest, Message, OpenRequest, ServerId, Writer,
    attention, encode_frame, messages,
};

const METER: &[u8] = &[0x0a, 0x01, b'E', b'M', b'H', 0x00, 0x00, 0x41, 0xf0, 0x45];

fn round_trip(bodies: &[Body<'_>]) {
    let mut payload = [0u8; 1024];
    let mut w = Writer::new(&mut payload);
    let written: Vec<Message<'_>> = bodies
        .iter()
        .enumerate()
        .map(|(i, &body)| {
            let m = Message {
                transaction_id: &[0x42, 0, 0, 0],
                group_no: 0,
                abort_on_error: u8::from(i == 0),
                body,
            };
            m.write(&mut w).unwrap();
            m
        })
        .collect();
    let n = w.position();
    let mut wire = [0u8; 2048];
    let m = encode_frame(&payload[..n], &mut wire).unwrap();

    let mut decoder = Decoder::new([0u8; 1024]);
    let mut seen = 0;
    decoder.push_slice(&wire[..m], |frame| {
        let decoded: Vec<_> = messages(frame.unwrap()).collect::<Result<_, _>>().unwrap();
        assert_eq!(decoded, written);
        seen += 1;
    });
    assert_eq!(seen, 1);
}

#[test]
fn a_client_session_round_trips() {
    round_trip(&[
        Body::OpenRequest(OpenRequest {
            codepage: None,
            client_id: b"hems-1",
            req_file_id: b"F42",
            server_id: Some(ServerId::new(METER)),
            username: Some(b"user"),
            password: Some(b"pin"),
            sml_version: Some(1),
        }),
        Body::GetListRequest(GetListRequest {
            client_id: b"hems-1",
            server_id: Some(ServerId::new(METER)),
            username: None,
            password: None,
            list_name: Some(&[1, 0, 98, 10, 255, 255]),
        }),
        Body::CloseRequest(CloseRequest { global_signature: None }),
    ]);
}

#[test]
fn every_optional_field_absent_round_trips() {
    round_trip(&[
        Body::OpenRequest(OpenRequest {
            codepage: None,
            client_id: b"c",
            req_file_id: b"",
            server_id: None,
            username: None,
            password: None,
            sml_version: None,
        }),
        Body::GetListRequest(GetListRequest {
            client_id: b"c",
            server_id: None,
            username: None,
            password: None,
            list_name: None,
        }),
        Body::CloseRequest(CloseRequest { global_signature: Some(&[0xAA; 20]) }),
    ]);
}

#[test]
fn an_attention_with_details_round_trips() {
    // attentionDetails is an SML_Tree; kept as raw bytes: List(3) { name, absent, absent }.
    let details = [0x73, 0x02, 0x07, 0x01, 0x01];
    round_trip(&[Body::Attention(Attention {
        server_id: ServerId::new(METER),
        number: &attention::AUTHENTICATION,
        message: Some(b"wrong password"),
        details: Some(&details),
    })]);
    round_trip(&[Body::Attention(Attention {
        server_id: ServerId::new(METER),
        number: &attention::OK,
        message: None,
        details: None,
    })]);
}

#[test]
fn an_untyped_body_round_trips_as_raw_bytes() {
    // A GetCosem.Res body (tag 0x801), which this crate keeps raw (no real use found).
    let raw = [0x73, 0x02, 0x01, 0x71, 0x02, 0x02, 0x73, 0x02, 0x03, 0x01, 0x01];
    round_trip(&[Body::Other { tag: 0x0000_0801, raw: &raw }]);
}

#[test]
fn an_attention_is_described() {
    let a = Attention {
        server_id: ServerId::new(METER),
        number: &attention::CHECKSUM,
        message: None,
        details: None,
    };
    assert_eq!(a.description(), Some("checksum faulty"));
}

/// Built in a `const`, like a simulator's register table.
const IMPORT_MAX: sml_kit::ListEntry<'static> =
    sml_kit::ListEntry::unsigned(sml_kit::Obis::ENERGY_IMPORT, sml_kit::Unit::WH, -1, u64::MAX);

// 006-builder-ergonomics/SR-001
#[test]
fn an_unsigned_register_round_trips_exactly() {
    use sml_kit::{ListEntry, Obis, SmlValue, Unit, readout, sim::Telegram};

    let entries = [ListEntry::unsigned(Obis::ENERGY_IMPORT, Unit::WH, -1, 123_456_789), IMPORT_MAX];
    let mut payload = [0u8; 256];
    let n = Telegram { server_id: METER, file_id: b"F", entries: &entries }.write(&mut payload).unwrap();
    // The value is `Unsigned` on the wire: TL byte 0x65 (4 bytes) before 123456789.
    assert!(payload[..n].windows(5).any(|w| w == [0x65, 0x07, 0x5b, 0xcd, 0x15]));
    let list = readout(&payload[..n]).unwrap();
    let decoded: Vec<_> = list.entries.iter().map(Result::unwrap).collect();
    assert_eq!(decoded, entries);
    assert_eq!(decoded[0].value, SmlValue::Uint(123_456_789));
    assert_eq!(decoded[0].quantity().unwrap().to_string(), "12345678.9 Wh");
    assert_eq!(decoded[1].quantity().unwrap().mantissa, i128::from(u64::MAX));
}

// 006-builder-ergonomics/SR-001
#[test]
fn every_quantity_keeps_an_unsigned_above_i64_max() {
    use sml_kit::{
        GetProfilePackResponse, NameList, Obis, PeriodEntry, ProfileColumn, ProfileColumns, ProfilePeriod,
        ProfilePeriods, ProfileValue, ProfileValues, SmlValue, Time, Unit,
    };

    let big = SmlValue::Uint(u64::MAX);
    let tree = PeriodEntry {
        obis: Obis::ENERGY_IMPORT,
        unit: Unit::WH,
        scaler: 0,
        value: big,
        value_signature: None,
    };
    assert_eq!(tree.quantity().unwrap().mantissa, i128::from(u64::MAX));
    let low = PeriodEntry { value: SmlValue::Int(i64::MIN), ..tree };
    assert_eq!(low.quantity().unwrap().mantissa, i128::from(i64::MIN));
    assert_eq!(PeriodEntry { value: SmlValue::Bool(true), ..tree }.quantity(), None);

    let columns = [ProfileColumn { obis: Obis::ENERGY_IMPORT, unit: Unit::WH, scaler: -1 }];
    let values = [ProfileValue::new(big)];
    let periods = [ProfilePeriod {
        val_time: Time::SecIndex(900),
        status: 0,
        values: ProfileValues::from_slice(&values),
        period_signature: None,
    }];
    let profile = GetProfilePackResponse {
        server_id: ServerId::new(METER),
        act_time: Time::SecIndex(1000),
        reg_period: 900,
        tree_path: NameList::from_slice(&[]),
        columns: ProfileColumns::from_slice(&columns),
        periods: ProfilePeriods::from_slice(&periods),
        rawdata: None,
        profile_signature: None,
    };
    let row = profile.periods.iter().next().unwrap().unwrap();
    let q = profile.quantity(&row, Obis::ENERGY_IMPORT).unwrap();
    assert_eq!((q.mantissa, q.exponent), (i128::from(u64::MAX), -1));
}
