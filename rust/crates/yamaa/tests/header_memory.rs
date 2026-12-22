#![cfg(feature = "yaml")]
//! What a check that reads its inputs' headers holds of them: a delimited
//! input no further than its header, and one input at a time.
//!
//! The seam is the facade's check with an allocator that counts, which
//! neither the benchmark reader nor the host fixtures have. Each bound
//! follows from what is read: a header within the first 64 KiB block needs
//! that block alone, while a plain Dataset-JSON file is held whole.
use std::fmt::Write as _;

use crate::support::{peak, Scratch};
use yamaa::{Engine, EngineOptions, HostLanguage};

const BYTES: usize = 4 * 1024 * 1024;

/// The most bytes a check with headers of a specification over `inputs`
/// holds. Each input stores `ID` and one row; `end` closes it.
fn held(name: &str, inputs: usize, contents: &str) -> usize {
    let scratch = Scratch::new("header-memory");
    let mut declared = String::new();
    let mut read = String::new();
    for index in 0..inputs {
        let path = format!("raw{index}.{name}");
        scratch.write(&path, contents);
        writeln!(declared, "  RAW{index}: {{path: {path}}}").unwrap();
        writeln!(
            read,
            "  - {{name: V{index}, type: str, derivation: RAW{index}.ID}}"
        )
        .unwrap();
    }
    let columns = (0..inputs)
        .map(|index| format!("V{index}"))
        .collect::<Vec<_>>();
    scratch.write(
        "spec.yaml",
        format!(
            "yamaa: \"1.0\"\ntype: spec\ndomain: TEST\nkeys: [V0]\ninput:\n{declared}columns:\n{read}output: {{path: out.csv, columns: [{}]}}\n",
            columns.join(", ")
        ),
    );
    let engine = Engine::new(EngineOptions::new(
        HostLanguage::Python,
        "yamaa".into(),
        "0".into(),
    ));
    let path = scratch.join("spec.yaml");
    let specification = engine.spec(path.to_str().unwrap()).headers(true);
    // The first check of a process also loads the shipped schemas.
    specification.check().unwrap();
    let start = peak::live();
    peak::take_peak();
    let check = specification.check().unwrap();
    let most = peak::take_peak();
    assert_eq!(
        check.unverified().rows(),
        0,
        "{name}: every header was read"
    );
    usize::try_from(most - start).unwrap()
}

#[test]
fn a_header_check_holds_a_delimited_input_no_further_than_its_header() {
    let records = "S1\n".repeat(BYTES / 3);
    let one = held("csv", 1, "ID\nS1\n");
    let large = held("csv", 1, &format!("ID\n{records}"));
    assert!(
        large < one + BYTES / 8,
        "{BYTES} bytes of records: {large} bytes held, against {one}"
    );
}

#[test]
fn a_header_check_holds_one_input_at_a_time() {
    let note = "x".repeat(BYTES);
    let contents = format!(
        "{{\"datasetJSONCreationDateTime\":\"2026-01-05T00:00:00\",\"datasetJSONVersion\":\"1.1.0\",\"itemGroupOID\":\"IG.RAW\",\"records\":1,\"name\":\"RAW\",\"label\":\"Raw\",\"columns\":[{{\"itemOID\":\"IT.ID\",\"name\":\"ID\",\"label\":\"ID\",\"dataType\":\"string\"}}],\"rows\":[[\"{note}\"]]}}"
    );
    let one = held("json", 1, &contents);
    let four = held("json", 4, &contents);
    assert!(one > BYTES, "a whole file is held: {one} bytes");
    assert!(
        four < one + BYTES / 2,
        "four inputs hold {four} bytes at most, one holds {one}"
    );
}
