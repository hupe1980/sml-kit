//! Arbitrary bytes straight into the message layer, under every option set, then
//! re-written: the parser, trees and profiles (list and pack), the DZG correction, the
//! status-word direction, `readout` and the
//! writer.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sml_kit::{Body, CrcCheck, Messages, ParseOptions, StatusWord, Tree, Writer, readout_with};

fn visit(t: Tree<'_>) {
    let _ = t.child(b"x");
    for child in t.children.into_iter().flatten().flatten() {
        visit(child);
    }
}

fuzz_target!(|data: &[u8]| {
    let off = ParseOptions { crc: CrcCheck::Off, ..ParseOptions::default() };
    for options in [off, ParseOptions::lenient(), off.with_dzg_power(true), ParseOptions { bare_time: true, ..off }] {
        let _ = readout_with(data, options);
        for m in Messages::new(data, options).flatten() {
            let mut buf = [0u8; 8192];
            let _ = m.write(&mut Writer::new(&mut buf));
            let _ = format!("{m:?}");
            match m.body {
                Body::GetListResponse(list) => {
                    let _ = list.server_id.to_string();
                    for layout in [StatusWord::Edl, StatusWord::Mme] {
                        let _ = (list.direction(layout), list.signed_power(layout));
                    }
                    for e in list.entries.into_iter().flatten() {
                        let _ = format!("{}", e.obis);
                        if let Some(q) = e.quantity() {
                            let _ = format!("{q}");
                            let _ = q.to_scale(-3);
                        }
                    }
                }
                Body::GetProcParameterResponse(r) => visit(r.tree),
                Body::SetProcParameterRequest(r) => visit(r.tree),
                Body::GetProfileListResponse(r) => {
                    for e in r.entries.into_iter().flatten() {
                        let _ = e.quantity();
                    }
                }
                Body::GetProfilePackResponse(p) => {
                    for row in p.periods.into_iter().flatten() {
                        for column in p.columns.into_iter().flatten() {
                            let _ = p.quantity(&row, column.obis);
                        }
                        let _ = row.values.into_iter().count();
                    }
                }
                _ => {}
            }
        }
    }
});
