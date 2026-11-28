//! Each named meter deviation fails by default and reads once named (SC-003), plus the
//! specification corners real meters use (FR-003, FR-004).
//!
//! The fixtures are written here, byte by byte, after the deviations seen in public
//! captures (research R3–R6); they are not copies of those captures.

use sml_kit::crc::{kermit, x25};
use sml_kit::{
    CrcCheck, Decoder, Error, Kind, Obis, ParseOptions, Quantity, SmlValue, Time, Unit, Writer, encode_frame,
    readout, readout_with,
};

/// How the fixture's message CRC is written.
#[derive(Clone, Copy)]
enum Crc {
    /// X-25, low byte first, as `Unsigned16`.
    Standard,
    /// KERMIT, high byte first (some Holley DTZ541).
    Kermit,
    /// X-25, high byte first.
    Swapped,
    /// X-25 low byte first, in exactly `n` bytes.
    Width(usize),
}

const DZG_AFFECTED: &[u8] = &[0x0a, 0x01, b'D', b'Z', b'G', 0x00, 0x02, 0x82, 0x22, 0x5e];
const ISK: &[u8] = &[0x0a, 0x01, b'I', b'S', b'K', 0x00, 0x04, 0x7a, 0x55, 0x44];

/// One GetListResponse message with `entries` (raw, already encoded), CRC per `crc`.
fn get_list(server_id: &[u8], entries: &[&[u8]], crc: Crc) -> Vec<u8> {
    let mut buf = vec![0u8; 1024];
    let mut w = Writer::new(&mut buf);
    w.list(6).unwrap();
    w.octet_string(b"tx").unwrap();
    w.unsigned(0, 1).unwrap();
    w.unsigned(0, 1).unwrap();
    w.list(2).unwrap();
    w.unsigned(0x701, 4).unwrap();
    w.list(7).unwrap();
    w.absent().unwrap();
    w.octet_string(server_id).unwrap();
    w.absent().unwrap();
    w.absent().unwrap();
    w.list(entries.len()).unwrap();
    for e in entries {
        w.raw(e).unwrap();
    }
    w.absent().unwrap();
    w.absent().unwrap();
    let covered = w.written().to_vec();
    match crc {
        Crc::Standard => w.unsigned(u64::from(x25(&covered).swap_bytes()), 2).unwrap(),
        Crc::Kermit => w.unsigned(u64::from(kermit(&covered)), 2).unwrap(),
        Crc::Swapped => w.unsigned(u64::from(x25(&covered)), 2).unwrap(),
        Crc::Width(n) => {
            let v = u64::from(x25(&covered).swap_bytes());
            w.tl(Kind::Unsigned, n).unwrap();
            w.raw(&v.to_be_bytes()[8 - n..]).unwrap();
        }
    }
    w.end_of_message().unwrap();
    let n = w.position();
    buf.truncate(n);
    buf
}

/// A list entry: OBIS, unit W, scaler −2, `value` as raw encoded bytes, `val_time` raw.
fn entry(obis: Obis, val_time: &[u8], value: &[u8]) -> Vec<u8> {
    let mut e = vec![0x77, 0x07];
    e.extend_from_slice(&obis.0);
    e.push(0x01); // status
    e.extend_from_slice(val_time);
    e.extend_from_slice(&[0x62, 27, 0x52, 0xFE]); // unit W, scaler -2
    e.extend_from_slice(value);
    e.push(0x01); // signature
    e
}

fn power(value: &[u8]) -> Vec<u8> {
    entry(Obis::POWER, &[0x01], value)
}

fn watts(hundredths: i128) -> Option<Quantity> {
    Some(Quantity { mantissa: hundredths, exponent: -2, unit: Some(Unit::W) })
}

// 001-real-meter-readiness/SR-003
#[test]
fn kermit_message_crc_needs_lenient() {
    let msg = get_list(ISK, &[&power(&[0x53, 0x01, 0x00])], Crc::Kermit);
    assert!(matches!(readout(&msg), Err(Error::MessageCrc { .. })));
    assert_eq!(readout_with(&msg, ParseOptions::lenient()).unwrap().quantity(Obis::POWER), watts(256));
}

// 001-real-meter-readiness/SR-003
#[test]
fn swapped_message_crc_needs_lenient() {
    let msg = get_list(ISK, &[&power(&[0x53, 0x01, 0x00])], Crc::Swapped);
    assert!(matches!(readout(&msg), Err(Error::MessageCrc { .. })));
    assert!(readout_with(&msg, ParseOptions { crc: CrcCheck::Lenient, ..ParseOptions::default() }).is_ok());
}

// 001-real-meter-readiness/SR-003
#[test]
fn kermit_frame_crc_needs_lenient() {
    let msg = get_list(ISK, &[&power(&[0x53, 0x01, 0x00])], Crc::Standard);
    let mut wire = vec![0u8; 512];
    let n = encode_frame(&msg, &mut wire).unwrap();
    let k = kermit(&wire[..n - 2]);
    wire[n - 2..n].copy_from_slice(&k.to_be_bytes());
    let decode = |crc| {
        let mut d = Decoder::new([0u8; 512]).with_crc_check(crc);
        let mut out = Vec::new();
        d.push_slice(&wire[..n], |f| out.push(f.map(<[u8]>::to_vec)));
        out
    };
    let strict = decode(CrcCheck::Strict);
    assert!(matches!(strict[..], [Err(Error::FrameCrc { .. })]), "{strict:?}");
    if let [Err(Error::FrameCrc { computed, found })] = strict[..] {
        assert_eq!(found, k, "the error names the received value");
        assert_eq!(computed, x25(&wire[..n - 2]));
    }
    assert_eq!(decode(CrcCheck::Lenient), [Ok(msg)]);
}

#[test]
fn time_without_choice_needs_bare_time() {
    // valTime sent as a bare Unsigned32 (Holley DTZ541-ZDBA, DDZ285).
    let e = entry(Obis::ENERGY_IMPORT, &[0x65, 0x00, 0x14, 0x8e, 0x03], &[0x63, 0x01, 0x00]);
    let msg = get_list(ISK, &[&e], Crc::Standard);
    let list = readout(&msg).unwrap();
    let err = list.entries.iter().next().unwrap().unwrap_err();
    assert_eq!(err, Error::UnexpectedType { expected: Kind::List, found: Kind::Unsigned });
    let opts = ParseOptions { bare_time: true, ..ParseOptions::default() };
    let e = readout_with(&msg, opts).unwrap().get(Obis::ENERGY_IMPORT).unwrap();
    assert_eq!(e.val_time, Some(Time::SecIndex(0x0014_8e03)));
    let e = readout_with(&msg, ParseOptions::lenient()).unwrap().get(Obis::ENERGY_IMPORT).unwrap();
    assert_eq!(e.val_time, Some(Time::SecIndex(0x0014_8e03)));
}

// 001-real-meter-readiness/SR-004
#[test]
fn dzg_short_negative_power_is_corrected_only_when_named() {
    // 356.24 W sent as Integer16 0x8b28, which reads -299.12 W.
    let msg = get_list(DZG_AFFECTED, &[&power(&[0x53, 0x8b, 0x28])], Crc::Standard);
    assert_eq!(readout(&msg).unwrap().quantity(Obis::POWER), watts(-29_912));
    assert_eq!(readout_with(&msg, ParseOptions::lenient()).unwrap().quantity(Obis::POWER), watts(-29_912));
    let dzg = ParseOptions::default().with_dzg_power(true);
    assert_eq!(readout_with(&msg, dzg).unwrap().quantity(Obis::POWER), watts(35_624));
    assert_eq!(
        readout_with(&msg, ParseOptions::lenient().with_dzg_power(true)).unwrap().quantity(Obis::POWER),
        watts(35_624)
    );
}

// 001-real-meter-readiness/SR-004
#[test]
fn dzg_correction_leaves_other_meters_and_long_negatives_alone() {
    let dzg = ParseOptions::default().with_dzg_power(true);
    let other = get_list(ISK, &[&power(&[0x53, 0x8b, 0x28])], Crc::Standard);
    assert_eq!(readout_with(&other, dzg).unwrap().quantity(Obis::POWER), watts(-29_912));
    // Affected meters send genuine negatives uncompressed: 55 ff fe 13 93 = -126061.
    let long = get_list(DZG_AFFECTED, &[&power(&[0x55, 0xff, 0xfe, 0x13, 0x93])], Crc::Standard);
    assert_eq!(readout_with(&long, dzg).unwrap().quantity(Obis::POWER), watts(-126_061));
    // Only active power is touched.
    let energy = entry(Obis::ENERGY_EXPORT, &[0x01], &[0x53, 0x8b, 0x28]);
    let msg = get_list(DZG_AFFECTED, &[&energy], Crc::Standard);
    assert_eq!(
        readout_with(&msg, dzg).unwrap().get(Obis::ENERGY_EXPORT).unwrap().value,
        SmlValue::Int(-29_912)
    );
}

#[test]
fn a_one_byte_message_crc_is_accepted_a_three_byte_one_is_not() {
    // Find a list whose CRC, read as the big-endian Unsigned16 on the wire, is below 256:
    // its first CRC byte is 0 and may be dropped.
    let (msg, crc) = (0u8..=255)
        .map(|b| {
            let e = power(&[0x52, b]);
            (get_list(ISK, &[&e], Crc::Standard), e)
        })
        .find_map(|(m, e)| {
            let covered_len = m.len() - 4; // 63 lo hi 00
            (m[covered_len + 1] == 0).then_some((m, e))
        })
        .expect("some value gives a CRC whose first wire byte is 0");
    let one = get_list(ISK, &[&crc], Crc::Width(1));
    assert_eq!(one.len(), msg.len() - 1);
    assert!(readout(&one).is_ok(), "Unsigned16 with its leading zero byte dropped");
    let three = get_list(ISK, &[&crc], Crc::Width(3));
    assert_eq!(readout(&three), Err(Error::InvalidLength));
}

#[test]
fn a_value_can_be_a_time() {
    // SML_Value choice smlTime: 72 62 01 <SML_Time> (Mennekes EDL40 does this).
    let time = [0x72, 0x62, 0x01, 0x72, 0x62, 0x02, 0x65, 0x65, 0x5f, 0x1c, 0x00];
    let e = entry(Obis::new(1, 0, 0, 9, 2, 255), &[0x01], &time);
    let msg = get_list(ISK, &[&e], Crc::Standard);
    let v = readout(&msg).unwrap().get(Obis::new(1, 0, 0, 9, 2, 255)).unwrap();
    assert_eq!(v.value, SmlValue::Time(Time::Timestamp(0x655f_1c00)));
    assert_eq!(v.quantity(), None);
    let unknown = [0x72, 0x62, 0x02, 0x62, 0x00];
    let msg = get_list(ISK, &[&entry(Obis::POWER, &[0x01], &unknown)], Crc::Standard);
    let err = readout(&msg).unwrap().entries.iter().next().unwrap().unwrap_err();
    assert_eq!(err, Error::UnknownChoice { what: "SML_Value", choice: 2 });
}

#[test]
fn a_frame_without_readings_is_named() {
    let mut buf = [0u8; 64];
    let mut w = Writer::new(&mut buf);
    sml_kit::Message {
        transaction_id: b"1",
        group_no: 0,
        abort_on_error: 0,
        body: sml_kit::Body::CloseResponse(sml_kit::CloseResponse { global_signature: None }),
    }
    .write(&mut w)
    .unwrap();
    let n = w.position();
    assert_eq!(readout(&buf[..n]), Err(Error::NoReadings));
}

#[test]
fn messages_report_where_they_failed() {
    let good = get_list(ISK, &[&power(&[0x52, 0x01])], Crc::Standard);
    let mut payload = good.clone();
    payload.extend_from_slice(&get_list(ISK, &[&power(&[0x52, 0x01])], Crc::Swapped));
    let mut messages = sml_kit::messages(&payload);
    assert!(messages.next().unwrap().is_ok());
    assert_eq!(messages.offset(), 0);
    assert!(messages.next().unwrap().is_err());
    assert_eq!(messages.offset(), good.len());
    assert!(messages.next().is_none());
}
