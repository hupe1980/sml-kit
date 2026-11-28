//! Real meters. The evidence the self round-trip in `telegram.rs` cannot give.
//!
//! - `tests/corpus/`: captures this repository may redistribute (see its README). They
//!   must read strictly, with the values written down here.
//! - `target/corpus/libsml-testing/`: the largest public collection, which has no
//!   licence and is therefore fetched, not committed (`just corpus`). The test is
//!   ignored unless run with `--ignored`; it fails if the collection is missing.

use std::path::{Path, PathBuf};

use sml_kit::{
    Body, CrcCheck, Decoder, Direction, Error, Message, Messages, Obis, ParseOptions, Quantity, StatusWord,
    Unit, Writer, readout, readout_with,
};

fn hex(path: impl AsRef<Path>) -> Vec<u8> {
    let text = std::fs::read_to_string(path).unwrap();
    let digits: Vec<u8> = text.bytes().filter(u8::is_ascii_hexdigit).collect();
    digits.chunks(2).map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap()).collect()
}

fn frames(bytes: &[u8], crc: CrcCheck) -> Vec<Result<Vec<u8>, Error>> {
    let mut decoder = Decoder::new(vec![0u8; 64 * 1024]).with_crc_check(crc);
    let mut out = Vec::new();
    decoder.push_slice(bytes, |f| out.push(f.map(<[u8]>::to_vec)));
    out
}

fn the_frame(file: &str) -> Vec<u8> {
    let mut all = frames(&hex(Path::new("tests/corpus").join(file)), CrcCheck::Strict);
    assert_eq!(all.len(), 1, "{file}");
    all.remove(0).unwrap()
}

fn q(mantissa: i128, exponent: i8, unit: Unit) -> Option<Quantity> {
    Some(Quantity { mantissa, exponent, unit: Some(unit) })
}

/// FR-019: every message, written again, reads back equal.
fn rewrites_equal(payload: &[u8], options: ParseOptions) {
    for m in Messages::new(payload, options) {
        let m = m.unwrap();
        let mut buf = vec![0u8; payload.len() * 2 + 64];
        let mut w = Writer::new(&mut buf);
        m.write(&mut w).unwrap();
        let n = w.position();
        let again = Message::read(&mut sml_kit::Reader::new(&buf[..n]), options).unwrap();
        assert_eq!(again, m);
    }
}

#[test]
fn emh_ehz_reads_strictly() {
    let frame = the_frame("emh-ehz-apollon77.hex");
    let list = readout(&frame).unwrap();
    assert_eq!(list.server_id.to_string(), "1 EMH00 04321349");
    assert_eq!(list.server_id.manufacturer(), Some("EMH"));
    assert_eq!(list.quantity(Obis::ENERGY_IMPORT), q(153_385_557, -1, Unit::WH));
    assert_eq!(list.quantity(Obis::ENERGY_IMPORT_T2), q(0, -1, Unit::WH));
    assert_eq!(list.quantity(Obis::POWER), q(5635, -1, Unit::W));
    assert_eq!(list.quantity(Obis::ENERGY_IMPORT).unwrap().to_string(), "15338555.7 Wh");
    assert_eq!(list.get(Obis::MANUFACTURER).unwrap().value, sml_kit::SmlValue::Bytes(b"EMH"));
    assert!(
        matches!(list.get(Obis::PUBLIC_KEY).unwrap().value, sml_kit::SmlValue::Bytes(k) if k.len() == 48)
    );
    rewrites_equal(&frame, ParseOptions::default());
}

#[test]
fn dzg_reads_strictly() {
    for (file, power) in [("dzg-sml2emeter-ok000.hex", 0), ("dzg-sml2emeter-ok256.hex", 256)] {
        let frame = the_frame(file);
        let list = readout(&frame).unwrap();
        assert_eq!(list.server_id.manufacturer(), Some("DZG"));
        assert_eq!(list.quantity(Obis::ENERGY_IMPORT), q(2_521_332, -1, Unit::WH), "{file}");
        assert_eq!(list.quantity(Obis::POWER), q(power, -2, Unit::W), "{file}");
        // A positive power below 327.68 W is not touched by the DZG correction.
        let fixed = readout_with(&frame, ParseOptions::default().with_dzg_power(true)).unwrap();
        assert_eq!(fixed.quantity(Obis::POWER), q(power, -2, Unit::W), "{file}");
        rewrites_equal(&frame, ParseOptions::default());
    }
}

fn collection() -> PathBuf {
    std::env::var_os("SML_CORPUS_DIR")
        .map_or_else(|| PathBuf::from("target/corpus/libsml-testing"), PathBuf::from)
}

/// What a capture in the external collection needs. Everything not listed reads
/// strictly with no error at all.
fn expectation(name: &str) -> (ParseOptions, bool) {
    let damaged = true;
    match name {
        // SML_Time without its choice tag (research R4).
        "HOLLEY_DTZ541-ZDBA" => (ParseOptions { bare_time: true, ..ParseOptions::default() }, !damaged),
        // Damaged dumps: frames with a bad CRC, or a start inside a frame. Every frame
        // that passes the CRC must still read.
        "DZG_DVS-7420.2V.G2_mtr1_error" | "dzg_dwsb20_2th_3byte" | "EasyMeter_Q3A_A1064V1009" => {
            (ParseOptions::default(), damaged)
        }
        _ => (ParseOptions::default(), !damaged),
    }
}

/// Damaged frames in the three damaged dumps: two frame CRCs, two starts inside a frame.
const DAMAGED_FRAMES: usize = 4;

/// SC-001 over the public collection: every CRC-valid frame reads, strictly or with
/// the allowance listed for its meter.
#[test]
#[ignore = "needs `just corpus`"]
fn public_collection_reads() {
    let dir = collection();
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}; run `just corpus`", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "bin"))
        .collect();
    files.sort();
    assert!(files.len() >= 37, "expected the pinned libsml-testing collection");
    let (mut read, mut damaged_frames) = (0, 0);
    for path in &files {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let (options, damaged) = expectation(name);
        let bytes = std::fs::read(path).unwrap();
        for frame in frames(&bytes, options.crc) {
            let Ok(frame) = frame else {
                assert!(damaged, "{name}: {frame:?}");
                damaged_frames += 1;
                continue;
            };
            for m in Messages::new(&frame, options) {
                let m = m.unwrap_or_else(|e| panic!("{name}: {e}"));
                if let Body::GetListResponse(list) = m.body {
                    for e in list.entries {
                        e.unwrap_or_else(|e| panic!("{name}: entry {e}"));
                    }
                }
            }
            if options == ParseOptions::default() {
                readout(&frame).unwrap_or_else(|e| panic!("{name}: {e}"));
            }
            rewrites_equal(&frame, options);
            read += 1;
        }
        // Strict mode must fail where an allowance is needed: the deviation is visible.
        if options != ParseOptions::default() {
            let strict_ok = frames(&bytes, CrcCheck::Strict)
                .into_iter()
                .flatten()
                .all(|f| readout(&f).is_ok_and(|l| l.entries.iter().all(|e| e.is_ok())));
            assert!(!strict_ok, "{name} no longer needs {options:?}");
        }
    }
    // The pinned collection: exact counts, so a regression cannot hide.
    assert_eq!((read, damaged_frames), (216, DAMAGED_FRAMES));
}

/// The DZG DVS74 sign bug on a real meter, and why the correction is not automatic.
#[test]
#[ignore = "needs `just corpus`"]
fn public_collection_dzg_sign_bug() {
    let frame_of = |name: &str| {
        let bytes = std::fs::read(collection().join(format!("{name}.bin"))).unwrap();
        frames(&bytes, CrcCheck::Strict).into_iter().flatten().next().unwrap()
    };
    let dzg = ParseOptions::default().with_dzg_power(true);

    // DVS-7412.2, serial 42083934 (an affected range): 356.24 W arrives as −299.12 W.
    let buggy = frame_of("DZG_DVS-7412.2_jmberg");
    assert_eq!(readout(&buggy).unwrap().quantity(Obis::POWER), q(-29_912, -2, Unit::W));
    assert_eq!(readout_with(&buggy, dzg).unwrap().quantity(Obis::POWER), q(35_624, -2, Unit::W));

    // DVS-7420.2V.G2, a generator with fixed firmware: −105.50 W is genuine and sent in
    // two bytes. The correction would corrupt it, which is why it is opt-in.
    let genuine = frame_of("DZG_DVS-7420.2V.G2_mtr2_neg");
    let power = readout(&genuine).unwrap().quantity(Obis::POWER).unwrap();
    assert!(power.mantissa < 0, "{power}");
    assert!(readout_with(&genuine, dzg).unwrap().quantity(Obis::POWER).unwrap().mantissa > 0);

    // The status word tells the two apart: bit 11 says import on the buggy meter (its
    // negative power is the bug) and export on the generator (its negative power is real).
    assert_eq!(readout(&buggy).unwrap().direction(StatusWord::Mme), Some(Direction::Import));
    assert_eq!(readout(&genuine).unwrap().direction(StatusWord::Mme), Some(Direction::Export));
}
