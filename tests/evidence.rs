//! Claims about the repository itself, checked so they cannot rot.

use std::fs::read_to_string;
use std::mem::size_of;

/// 001-real-meter-readiness/SR-005: no signature field is presented as verified.
#[test]
fn every_signature_field_says_it_is_not_verified() {
    let mut fields = 0;
    for file in ["src/message.rs", "src/tree.rs"] {
        let src = read_to_string(file).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let is_field = trimmed.starts_with("pub ")
                && trimmed.split(':').next().is_some_and(|n| n.contains("signature"));
            if is_field {
                fields += 1;
                let doc: String = lines[..i]
                    .iter()
                    .rev()
                    .take_while(|l| l.trim_start().starts_with("///"))
                    .copied()
                    .collect();
                assert!(doc.to_lowercase().contains("not verified"), "{file}: {trimmed}");
            }
        }
    }
    // global ×2, list, value, period, period entry value, tupel ×2
    assert_eq!(fields, 8);
    let threat_model = read_to_string("THREAT_MODEL.md").unwrap();
    assert!(threat_model.contains("**not verified**"));
}

/// 001-real-meter-readiness/SR-009: the unlicensed collection is pinned and never packaged.
#[test]
fn the_external_corpus_is_pinned_and_not_packaged() {
    let justfile = read_to_string("justfile").unwrap();
    let rev = justfile.lines().find_map(|l| l.trim().strip_prefix("rev=")).expect("corpus recipe pins rev=");
    assert!(
        rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()),
        "full commit id, not a branch: {rev}"
    );
    assert!(justfile.contains("dir=target/corpus/"), "fetched into the ignored target/ directory");
    let manifest = read_to_string("Cargo.toml").unwrap();
    let include = manifest.lines().find(|l| l.starts_with("include")).unwrap();
    assert!(!include.contains("tests") && !include.contains("target"), "{include}");
}

/// A message is a stack value on a microcontroller: keep it small. On a 64-bit host
/// pointers are twice their Cortex-M size, so this budget is about 250 bytes there.
#[test]
fn a_message_fits_a_small_stack() {
    assert!(size_of::<sml_kit::Message<'_>>() <= 400, "{}", size_of::<sml_kit::Message<'_>>());
    assert!(size_of::<sml_kit::ListEntry<'_>>() <= 80);
}

/// 003-release-readiness/SR-001: every CI tool from crates.io is pinned and locked, and
/// workflows default to read-only permissions.
#[test]
fn ci_tools_are_pinned_and_workflows_read_only() {
    for file in [".github/workflows/ci.yml", ".github/workflows/release.yml", ".github/workflows/pages.yml"] {
        let yml = read_to_string(file).unwrap();
        assert!(yml.contains("permissions:\n  contents: read"), "{file}: read-only default");
        for line in yml.lines().filter(|l| l.contains("cargo install")) {
            let version = line.split("--version ").nth(1).and_then(|v| v.split_whitespace().next());
            let exact = version
                .is_some_and(|v| v.split('.').count() == 3 && v.split('.').all(|p| p.parse::<u32>().is_ok()));
            assert!(line.contains("--locked") && exact, "{file}: {line}");
        }
    }
}
