//! The energy direction from the status word, and the sign it gives a power without one.

use std::path::PathBuf;

use sml_kit::{
    CrcCheck, Decoder, Direction, GetListResponse, ListEntries, ListEntry, Obis, ServerId, StatusWord, Unit,
    readout,
};

fn list<'a>(entries: &'a [ListEntry<'a>]) -> GetListResponse<'a> {
    GetListResponse {
        client_id: None,
        server_id: ServerId::new(b"\x0a\x01DZG\x00\x02\x82\x2c\x3e"),
        list_name: None,
        act_sensor_time: None,
        entries: ListEntries::from_slice(entries),
        list_signature: None,
        act_gateway_time: None,
    }
}

fn energy(obis: Obis, status: Option<u64>) -> ListEntry<'static> {
    ListEntry { status, ..ListEntry::number(obis, Unit::WH, -1, 1) }
}

const POWER: ListEntry<'static> = ListEntry::number(Obis::POWER, Unit::W, 0, 230);
const NEGATIVE_POWER: ListEntry<'static> = ListEntry::number(Obis::POWER, Unit::W, 0, -230);

// 005-profiles-and-direction/SR-003
#[test]
fn each_layout_reads_its_own_bit() {
    // The DVS-7420 generator's status: bit 11 set, bit 5 clear.
    let entries = [energy(Obis::ENERGY_IMPORT, Some(0x1c_6904)), POWER];
    assert_eq!(list(&entries).direction(StatusWord::Mme), Some(Direction::Export));
    assert_eq!(list(&entries).direction(StatusWord::Edl), Some(Direction::Import));
    // The ED300L feeding in: bit 5 set, bit 11 clear.
    let entries = [energy(Obis::ENERGY_IMPORT, Some(0x1b0)), POWER];
    assert_eq!(list(&entries).direction(StatusWord::Edl), Some(Direction::Export));
    assert_eq!(list(&entries).direction(StatusWord::Mme), Some(Direction::Import));
}

#[test]
fn the_status_of_export_energy_is_used_when_import_has_none() {
    let entries = [energy(Obis::ENERGY_IMPORT, None), energy(Obis::ENERGY_EXPORT, Some(0x20)), POWER];
    assert_eq!(list(&entries).direction(StatusWord::Edl), Some(Direction::Export));
    let entries = [energy(Obis::ENERGY_IMPORT, None), POWER];
    assert_eq!(list(&entries).direction(StatusWord::Edl), None);
    // No status: the power is returned as sent.
    assert_eq!(list(&entries).signed_power(StatusWord::Edl).unwrap().to_string(), "230 W");
}

// 005-profiles-and-direction/SR-003
#[test]
fn signed_power_negates_only_an_unsigned_export() {
    let export = Some(0x20);
    let import = Some(0x00);
    for (status, power, expected) in [
        (export, POWER, "-230 W"),
        (export, NEGATIVE_POWER, "-230 W"), // already signed by the meter
        (import, POWER, "230 W"),
        (import, NEGATIVE_POWER, "-230 W"), // a disagreement: returned as sent
    ] {
        let entries = [energy(Obis::ENERGY_IMPORT, status), power];
        assert_eq!(list(&entries).signed_power(StatusWord::Edl).unwrap().to_string(), expected);
    }
    let entries = [energy(Obis::ENERGY_IMPORT, export)];
    assert_eq!(list(&entries).signed_power(StatusWord::Edl), None, "no power entry");
}

#[test]
fn a_direction_is_printed_with_its_register() {
    assert_eq!(Direction::Import.to_string(), "import (+A)");
    assert_eq!(Direction::Export.to_string(), "export (−A)");
}

fn first_list(name: &str) -> Vec<u8> {
    let dir = std::env::var_os("SML_CORPUS")
        .map_or_else(|| PathBuf::from("target/corpus/libsml-testing"), PathBuf::from);
    let bytes = std::fs::read(dir.join(format!("{name}.bin")))
        .unwrap_or_else(|e| panic!("{name}: {e}; run `just corpus`"));
    let mut decoder = Decoder::new(vec![0u8; 8192]).with_crc_check(CrcCheck::Lenient);
    let mut found = None;
    decoder.push_slice(&bytes, |f| {
        if let (None, Ok(f)) = (&found, f) {
            if readout(f).is_ok() {
                found = Some(f.to_vec());
            }
        }
    });
    found.unwrap_or_else(|| panic!("{name}: no readout"))
}

// 005-profiles-and-direction/SR-003
/// Every capture in the public collection whose direction is known from its name or its
/// power sign agrees with the documented bit of its layout.
#[test]
#[ignore = "needs `just corpus`"]
fn public_collection_directions_match_the_documented_bits() {
    use Direction::{Export, Import};
    for (name, layout, expected) in [
        ("EMH-ED300L_consumption", StatusWord::Edl, Import),
        ("EMH-ED300L_delivery", StatusWord::Edl, Export),
        ("ISKRA_MT175_D1A52-V22-K0t", StatusWord::Edl, Export), // power sent negative
        ("ISKRA_MT175_eHZ", StatusWord::Edl, Import),
        ("EasyMeter_Q3A_A1064V1009", StatusWord::Edl, Import),
        ("DZG_DVS-7420.2V.G2_mtr2", StatusWord::Mme, Import),
        ("DZG_DVS-7420.2V.G2_mtr2_neg", StatusWord::Mme, Export), // a generator
        ("dzg_dwsb20_2th_2byte", StatusWord::Mme, Export),
        ("HOLLEY_DTZ541-BDBA_with_PIN", StatusWord::Mme, Import),
        ("EMH_mME40-AE6AKF0K0", StatusWord::Mme, Import),
        ("ITRON_OpenWay-3.HZ_with_PIN", StatusWord::Mme, Import),
    ] {
        let frame = first_list(name);
        let list = readout(&frame).unwrap();
        assert_eq!(list.direction(layout), Some(expected), "{name}");
        let power = list.quantity(Obis::POWER);
        let signed = list.signed_power(layout);
        if let (Some(p), Some(s)) = (power, signed) {
            // Every one of these meters signs its power itself: the status agrees with it.
            assert_eq!(p, s, "{name}");
            assert_eq!(p.mantissa < 0, expected == Export, "{name}: {p}");
        }
    }
}
