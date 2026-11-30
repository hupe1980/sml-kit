//! `SML_GetProfilePack.Res`: a profile as column headers once, then rows of bare values.

use sml_kit::{
    Body, Error, GetProfilePackResponse, Message, NameList, Obis, ProfileColumn, ProfileColumns,
    ProfilePeriod, ProfilePeriods, ProfileValue, ProfileValues, ServerId, SmlValue, Time, Unit, Writer,
    messages,
};

const LOAD_PROFILE: &[u8] = &[0x01, 0x00, 0x63, 0x01, 0x00, 0xFF];

/// One message around `body`, with its CRC.
fn message(body: &[u8]) -> Vec<u8> {
    let mut msg = vec![0x76, 0x02, 0x00, 0x62, 0x00, 0x62, 0x00];
    msg.extend_from_slice(body);
    let crc = sml_kit::crc::x25(&msg);
    msg.push(0x63);
    msg.extend_from_slice(&crc.to_le_bytes());
    msg.push(0x00);
    msg
}

/// Encoded by hand after the grammar (libsml `sml_get_profile_pack_response.c`), not by
/// this crate's writer: two columns (A+ in 0.1 Wh, A− in Wh), two rows.
fn hand_encoded() -> Vec<u8> {
    let mut b = vec![0x72, 0x63, 0x03, 0x01, 0x78]; // body List(2) { tag 0x301, List(8)
    b.extend([0x03, b'A', b'B']); // serverId
    b.extend([0x72, 0x62, 0x01, 0x65, 0x00, 0x00, 0x07, 0x08]); // actTime secIndex 1800
    b.extend([0x63, 0x03, 0x84]); // regPeriod 900
    b.extend([0x71, 0x07, 0x01, 0x00, 0x63, 0x01, 0x00, 0xFF]); // treePath 1-0:99.1.0
    b.push(0x72); // header_List
    b.extend([0x73, 0x07, 0x01, 0x00, 0x01, 0x08, 0x00, 0xFF, 0x62, 0x1E, 0x52, 0xFF]);
    b.extend([0x73, 0x07, 0x01, 0x00, 0x02, 0x08, 0x00, 0xFF, 0x62, 0x1E, 0x52, 0x00]);
    b.push(0x72); // period_List
    for (time, a_plus, a_minus) in [(900u16, 12_345u16, 7u8), (1800, 12_400, 9)] {
        b.extend([0x74, 0x72, 0x62, 0x01, 0x63]); // List(4) { valTime secIndex
        b.extend(time.to_be_bytes());
        b.extend([0x62, 0x00, 0x72]); // status 0, value_List(2)
        b.extend([0x72, 0x63]);
        b.extend(a_plus.to_be_bytes());
        b.push(0x01); // valueSignature absent
        b.extend([0x72, 0x62, a_minus, 0x01]);
        b.push(0x01); // periodSignature absent
    }
    b.extend([0x01, 0x01]); // rawdata, profileSignature absent
    message(&b)
}

#[test]
fn a_hand_encoded_profile_pack_reads_and_scales_by_its_header() {
    let wire = hand_encoded();
    let Message { body: Body::GetProfilePackResponse(p), .. } = messages(&wire).next().unwrap().unwrap()
    else {
        panic!("not typed")
    };
    assert_eq!(p.server_id.as_bytes(), b"AB");
    assert_eq!((p.act_time, p.reg_period), (Time::SecIndex(1800), 900));
    assert_eq!(p.tree_path.iter().next(), Some(Ok(LOAD_PROFILE)));
    assert_eq!(p.columns.len(), 2);
    let rows: Vec<_> = p
        .periods
        .iter()
        .map(|row| {
            let row = row.unwrap();
            let a_plus = p.quantity(&row, Obis::ENERGY_IMPORT).unwrap().to_string();
            let a_minus = p.quantity(&row, Obis::ENERGY_EXPORT).unwrap().to_string();
            (row.val_time, a_plus, a_minus)
        })
        .collect();
    assert_eq!(
        rows,
        [
            (Time::SecIndex(900), "1234.5 Wh".to_string(), "7 Wh".to_string()),
            (Time::SecIndex(1800), "1240.0 Wh".to_string(), "9 Wh".to_string()),
        ]
    );
    assert_eq!(p.quantity(&p.periods.iter().next().unwrap().unwrap(), Obis::POWER), None);
}

#[test]
fn a_decoded_profile_pack_writes_back_to_the_same_message() {
    let wire = hand_encoded();
    let decoded = messages(&wire).next().unwrap().unwrap();
    // The writer uses the specification's widths (tag Unsigned32, status Unsigned64), so
    // the bytes may be longer than the compact hand encoding; the message is the same.
    let mut out = vec![0u8; 2 * wire.len()];
    let mut w = Writer::new(&mut out);
    decoded.write(&mut w).unwrap();
    let n = w.position();
    // Same structure and values: decoding the rewritten bytes gives the same message.
    assert_eq!(messages(&out[..n]).next().unwrap().unwrap(), decoded);
}

#[test]
fn a_built_profile_pack_equals_the_decoded_one() {
    let columns = [ProfileColumn { obis: Obis::ENERGY_IMPORT, unit: Unit::WH, scaler: -1 }];
    let values = [ProfileValue { value: SmlValue::Uint(42), value_signature: Some(&[0x5A; 48]) }];
    let periods = [ProfilePeriod {
        val_time: Time::SecIndex(900),
        status: 0x8000,
        values: ProfileValues::from_slice(&values),
        period_signature: None,
    }];
    let built = GetProfilePackResponse {
        server_id: ServerId::new(b"AB"),
        act_time: Time::SecIndex(1000),
        reg_period: 900,
        tree_path: NameList::from_slice(&[LOAD_PROFILE]),
        columns: ProfileColumns::from_slice(&columns),
        periods: ProfilePeriods::from_slice(&periods),
        rawdata: Some(b"raw"),
        profile_signature: Some(&[0x11; 4]),
    };
    let msg = Message {
        transaction_id: b"tx",
        group_no: 0,
        abort_on_error: 0,
        body: Body::GetProfilePackResponse(built),
    };
    let mut out = [0u8; 512];
    let mut w = Writer::new(&mut out);
    msg.write(&mut w).unwrap();
    let n = w.position();
    assert_eq!(messages(&out[..n]).next().unwrap().unwrap(), msg);
}

#[test]
fn a_built_row_shorter_than_the_header_has_no_value_for_the_missing_column() {
    let columns = [
        ProfileColumn { obis: Obis::ENERGY_IMPORT, unit: Unit::WH, scaler: 0 },
        ProfileColumn { obis: Obis::ENERGY_EXPORT, unit: Unit::WH, scaler: 0 },
    ];
    let values = [ProfileValue::new(SmlValue::Uint(1))];
    let row = ProfilePeriod {
        val_time: Time::SecIndex(1),
        status: 0,
        values: ProfileValues::from_slice(&values),
        period_signature: None,
    };
    let p = GetProfilePackResponse {
        server_id: ServerId::new(b"AB"),
        act_time: Time::SecIndex(1),
        reg_period: 0,
        tree_path: NameList::from_slice(&[]),
        columns: ProfileColumns::from_slice(&columns),
        periods: ProfilePeriods::from_slice(&[]),
        rawdata: None,
        profile_signature: None,
    };
    assert_eq!(p.quantity(&row, Obis::ENERGY_IMPORT).unwrap().to_string(), "1 Wh");
    assert_eq!(p.quantity(&row, Obis::ENERGY_EXPORT), None);
}

// 005-profiles-and-direction/SR-002
#[test]
fn a_decoded_row_with_a_value_missing_is_an_error_not_a_hole() {
    // Two columns, one row with a single value: TR-03109-1 Anlage IV (77) forbids it.
    let mut b = vec![0x72, 0x63, 0x03, 0x01, 0x78, 0x03, b'A', b'B'];
    b.extend([0x72, 0x62, 0x01, 0x62, 0x01, 0x62, 0x00, 0x71, 0x07, 0x01, 0x00, 0x63, 0x01, 0x00, 0xFF]);
    b.push(0x72);
    b.extend([0x73, 0x07, 0x01, 0x00, 0x01, 0x08, 0x00, 0xFF, 0x62, 0x1E, 0x52, 0xFF]);
    b.extend([0x73, 0x07, 0x01, 0x00, 0x02, 0x08, 0x00, 0xFF, 0x62, 0x1E, 0x52, 0x00]);
    b.extend([0x71, 0x74, 0x72, 0x62, 0x01, 0x62, 0x01, 0x62, 0x00, 0x71, 0x72, 0x62, 0x05, 0x01, 0x01]);
    b.extend([0x01, 0x01]);
    assert_eq!(messages(&message(&b)).next().unwrap(), Err(Error::ListLength { expected: 2, found: 1 }));
}

#[test]
fn a_profile_pack_of_the_wrong_shape_is_an_error() {
    // List(7) instead of List(8).
    let wire = message(&[0x72, 0x63, 0x03, 0x01, 0x77, 0x03, b'A', b'B', 0x01, 0x01, 0x01, 0x01, 0x01, 0x01]);
    assert_eq!(messages(&wire).next().unwrap(), Err(Error::ListLength { expected: 8, found: 7 }));
}

// 005-profiles-and-direction/SR-001
#[test]
fn every_corruption_of_a_profile_pack_is_an_error_or_a_value_never_a_panic() {
    let wire = hand_encoded();
    let touch = |bytes: &[u8]| {
        for m in sml_kit::Messages::new(
            bytes,
            sml_kit::ParseOptions { crc: sml_kit::CrcCheck::Off, ..Default::default() },
        )
        .flatten()
        {
            if let Body::GetProfilePackResponse(p) = m.body {
                for row in p.periods.iter().flatten() {
                    for column in p.columns.iter().flatten() {
                        let _ = p.quantity(&row, column.obis);
                    }
                    let _ = row.values.iter().count();
                }
            }
        }
    };
    for len in 0..wire.len() {
        touch(&wire[..len]);
    }
    for at in 0..wire.len() {
        for byte in [0x00, 0x01, 0x0F, 0x7F, 0x80, 0xFF] {
            let mut bad = wire.clone();
            bad[at] = byte;
            touch(&bad);
        }
    }
}

#[test]
fn a_value_without_signature_is_one_call() {
    let v = ProfileValue::new(SmlValue::Uint(7));
    assert_eq!(v, ProfileValue { value: SmlValue::Uint(7), value_signature: None });
    let mut buf = [0u8; 16];
    let mut w = Writer::new(&mut buf);
    sml_kit::Element::write(&v, &mut w).unwrap();
    let n = w.position();
    assert_eq!(&buf[..n], [0x72, 0x62, 0x07, 0x01]);
}
