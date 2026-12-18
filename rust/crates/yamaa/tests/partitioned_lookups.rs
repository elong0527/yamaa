#![cfg(feature = "yaml")]
//! Partitioned lookups (#4191): a specification whose other inputs are read
//! only through lookups reads them whole, before any partition, and reads
//! its driver input by partition, so a run holds one partition of the
//! driver input and each other input whole (LIMIT-3). A lookup into
//! another input is partition-safe: no partition of the driver input
//! produces or changes a record of it.
//!
//! Each case states the whole-table output by hand. The seam is the
//! facade's partitioned engine mode, which neither the benchmark reader nor
//! the host fixtures run, and an input beyond the former row limit, which no
//! fixture can hold.
use std::num::NonZeroUsize;

use crate::support::{issues, Scratch};
use yamaa::{CancellationToken, Engine, EngineOptions, HostLanguage, Partitions};

fn saved(
    spec: &str,
    src: &str,
    adsl: &str,
    partitions: Option<Partitions>,
) -> Result<String, String> {
    let scratch = Scratch::new("partitioned-lookups");
    scratch.write("spec.yaml", spec);
    scratch.write("src.csv", src);
    scratch.write("adsl.csv", adsl);
    let options = EngineOptions::new(HostLanguage::Python, "yamaa".into(), "0".into());
    let engine = Engine::new(match partitions {
        Some(partitions) => options.with_partitions(partitions),
        None => options,
    });
    let mut run = engine
        .spec(scratch.join("spec.yaml").to_str().unwrap())
        .run()
        .unwrap();
    if run.output().is_none() {
        return Err(issues(&run.diagnostics()));
    }
    run.save(&CancellationToken::new()).unwrap();
    Ok(std::fs::read_to_string(scratch.join("out.csv")).unwrap())
}

fn spec(input: &str, intermediates: &str, arm: &str) -> String {
    format!(
        "yamaa: \"1.0\"\ntype: spec\ndomain: TEST\nkeys: [ID]\nbase: SRC\ninput:\n{input}output: {{path: out.csv, columns: [ID, SUBJ, ARM]}}\n{intermediates}columns:\n  - {{name: ID, type: int, derivation: SRC.ID}}\n  - {{name: SUBJ, type: str, derivation: SRC.SUBJ}}\n  - {{name: ARM, type: str, derivation: {arm}}}\n"
    )
}

const INPUTS: &str =
    "  SRC: {path: src.csv, types: {ID: int}}\n  ADSL: {path: adsl.csv, key: [SUBJ]}\n";
const SRC: &str = "ID,SUBJ\n1,a\n2,a\n3,b\n";
const ADSL: &str = "SUBJ,ARM\na,P\nb,T\n";

fn refused(path: &str) -> String {
    format!(
        r#"Error engine engine_rejected None ["{path}"] {{"code":"partition_global","step":"execute"}} None None"#
    )
}

/// Each lookup runs over one-record partitions with no fallback:
/// - an intermediate keyed on ADSL that derives the arm from ADSL's records
///   is refused, since each partition would derive them again;
/// - an intermediate over SRC keyed by ID is refused, since its records
///   span every partition;
/// - a check that reads an intermediate keyed on ADSL is refused at the
///   check, since checks run once over every partition's candidates, where
///   no driver record is held for the intermediate's filter to read.
#[test]
fn a_lookup_into_another_input_divides_and_a_lookup_into_the_driver_input_does_not() {
    let one = Partitions::new(NonZeroUsize::MIN);
    let keyed = Partitions::by_keys(NonZeroUsize::MIN, NonZeroUsize::MIN);
    let arms = "ID,SUBJ,ARM\n1,a,P\n2,a,P\n3,b,T\n";
    let adsl_first =
        "  ADSL: {path: adsl.csv, key: [SUBJ]}\n  SRC: {path: src.csv, types: {ID: int}}\n";
    let named = "  SRC: {path: src.csv, types: {ID: int}}\n  ADSL: adsl.csv\n";
    let checked = spec(
        named,
        "intermediates:\n  - {id: SBJ, dataset: ADSL, key: [SUBJ], filter: 'ADSL.SUBJ = SRC.SUBJ'}\n",
        "SBJ.ARM",
    ) + "verifications:\n  - assert: {when: 'SBJ.ARM IS NOT NULL', require: 'ARM = SBJ.ARM'}\n";
    let cases: [(&str, String, Option<&str>, &str); 6] = [
        (
            "ADSL read by its declared key",
            spec(INPUTS, "", "ADSL.ARM"),
            None,
            arms,
        ),
        (
            "ADSL declared before SRC",
            spec(adsl_first, "", "ADSL.ARM"),
            None,
            arms,
        ),
        (
            "an intermediate keyed on ADSL",
            spec(
                named,
                "intermediates:\n  - {id: SBJ, dataset: ADSL, key: [SUBJ]}\n",
                "SBJ.ARM",
            ),
            None,
            arms,
        ),
        (
            "an intermediate keyed on ADSL that derives the arm",
            spec(
                named,
                "intermediates:\n  - id: SBJ\n    dataset: ADSL\n    key: [SUBJ]\n    derivations: {ARMD: ADSL.ARM}\n",
                "SBJ.ARMD",
            ),
            Some("columns.ARM.derivation.source"),
            arms,
        ),
        (
            "an intermediate over SRC keyed by ID",
            spec(
                named,
                "intermediates:\n  - {id: OWN, dataset: SRC, key: [ID]}\n",
                "OWN.SUBJ",
            ),
            Some("columns.ARM.derivation.source"),
            "ID,SUBJ,ARM\n1,a,a\n2,a,a\n3,b,b\n",
        ),
        (
            "a check that reads an intermediate keyed on ADSL, filtered by the record's SUBJ",
            checked,
            Some("verifications[0].assert"),
            arms,
        ),
    ];
    for (label, spec, refusal, output) in cases {
        assert_eq!(
            saved(&spec, SRC, ADSL, None),
            Ok(output.to_owned()),
            "{label}: the whole-table run"
        );
        for (division, partitions) in [("one record", one), ("one key", keyed)] {
            let expected = match refusal {
                Some(path) => Err(refused(path)),
                None => Ok(output.to_owned()),
            };
            assert_eq!(
                saved(&spec, SRC, ADSL, Some(partitions)),
                expected,
                "{label}: partitions of {division}"
            );
            assert_eq!(
                saved(
                    &spec,
                    SRC,
                    ADSL,
                    Some(partitions.with_whole_table_fallback())
                ),
                Ok(output.to_owned()),
                "{label}: partitions of {division} with the fallback"
            );
        }
    }
}

/// The input and the run take minutes unoptimized, so the test runs in the
/// optimized `release-test` profile, as the native lane runs every test, and
/// no other test beyond the row limit runs beside it
/// (`support::beyond_the_row_limit`).
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "a 10,000,002-record driver input runs in the optimized release-test profile"
)]
fn a_driver_input_beyond_the_row_limit_beside_a_lookup_input_runs_by_partition() {
    use std::io::Write as _;
    let _alone = crate::support::beyond_the_row_limit();
    let records = 10_000_002;
    let scratch = Scratch::new("partitioned-lookups-limit");
    scratch.write("spec.yaml", spec(INPUTS, "", "ADSL.ARM"));
    scratch.write("adsl.csv", ADSL);
    let mut src = std::io::BufWriter::new(std::fs::File::create(scratch.join("src.csv")).unwrap());
    writeln!(src, "ID,SUBJ").unwrap();
    for id in 1..=records {
        writeln!(src, "{id},{}", if id % 2 == 1 { "a" } else { "b" }).unwrap();
    }
    src.flush().unwrap();
    drop(src);
    let options = EngineOptions::new(HostLanguage::Python, "yamaa".into(), "0".into());
    let million = Partitions::new(NonZeroUsize::new(1_000_000).unwrap());
    let mut run = Engine::new(options.with_partitions(million))
        .spec(scratch.join("spec.yaml").to_str().unwrap())
        .run()
        .unwrap();
    let rows = run
        .output()
        .unwrap_or_else(|| panic!("{}", issues(&run.diagnostics())))
        .rows();
    run.save(&CancellationToken::new()).unwrap();
    let saved = std::fs::read_to_string(scratch.join("out.csv")).unwrap();
    let last = saved.lines().rev().take(2).collect::<Vec<_>>();
    assert_eq!(
        (rows, saved.lines().count(), last),
        (records, records + 1, vec!["10000002,b,T", "10000001,a,P"]),
        "the output's rows, the saved file's lines and its last two"
    );
}
