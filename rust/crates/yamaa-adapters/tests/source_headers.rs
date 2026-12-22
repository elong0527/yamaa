//! A source's schema read from its header alone, beside the one its whole
//! decoding gives.
//!
//! Seam: `source_decoding::header_schema` over every profile, the binary ones
//! among them, whose files no case's text states. What a check reports of the
//! schema is a case of the application suite's
//! `fixtures/diagnostics/check_headers.json`.
#![cfg(all(feature = "parquet", feature = "readstat"))]

use std::path::Path;
use yamaa_adapters::source_decoding::{decode_source, header_end, header_schema, Error};
use yamaa_core::{
    csv_source::FixedWidth,
    specification::{SourceDeclaration, SourceInterpretation, SourceProfile},
    table::{TableAccess, TableSchema},
    value::ColumnType,
};

fn declaration(name: &str) -> SourceDeclaration {
    SourceDeclaration {
        name: "SRC".into(),
        path: name.into(),
        types: vec![],
        profile: SourceProfile::from_path(name).unwrap(),
        // A Transport file stores no encoding, so its input declares one.
        encoding: name.ends_with(".xpt").then(|| "windows-1252".into()),
        byte_order_mark: false,
        fixed_width: None,
        empty_string_present: false,
        ordinal: None,
    }
}

fn header(source: &SourceDeclaration, bytes: &[u8]) -> Result<TableSchema, Error> {
    header_schema(source, bytes, SourceInterpretation::Ordinary)
}

fn whole(source: &SourceDeclaration, bytes: &[u8]) -> Result<TableSchema, Error> {
    decode_source(source, bytes, SourceInterpretation::Ordinary, None)
        .map(|table| table.schema().clone())
}

fn sas(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/sas")
            .join(name),
    )
    .unwrap()
}

const DATASET_JSON: &str = concat!(
    r#"{"datasetJSONCreationDateTime":"2026-10-24T09:00:00","datasetJSONVersion":"1.1.0","#,
    r#""itemGroupOID":"IG.DM","records":1,"name":"DM","label":"Demographics","columns":["#,
    r#"{"itemOID":"IT.ID","name":"ID","label":"Identifier","dataType":"string"},"#,
    r#"{"itemOID":"IT.AGE","name":"AGE","label":"Age","dataType":"integer"},"#,
    r#"{"itemOID":"IT.DT","name":"DT","label":"Date","dataType":"date"}]"#,
);

/// Every file, of each profile, whose records decode: its header gives the
/// same names and types, in the same order, with the ordinal a declaration
/// adds.
#[test]
fn a_header_gives_the_schema_that_the_whole_source_decodes_to() {
    let mut cases: Vec<(SourceDeclaration, Vec<u8>)> = vec![
        (
            SourceDeclaration {
                types: vec![("AGE".into(), ColumnType::Int)],
                ..declaration("dm.csv")
            },
            b"ID,AGE\nS1,30\n".to_vec(),
        ),
        (
            declaration("dm.csv"),
            b"\"I,D\",\"A\nGE\"\r\nS1,30\r\n".to_vec(),
        ),
        (declaration("dm.csv"), b"ID,AGE".to_vec()),
        (
            declaration("dm.json"),
            format!("{DATASET_JSON},\"rows\":[[\"S1\",30,\"2026-01-05\"]]}}\n").into_bytes(),
        ),
        (
            declaration("dm.ndjson"),
            format!("{DATASET_JSON}}}\n[\"S1\",30,\"2026-01-05\"]\n").into_bytes(),
        ),
    ];
    for name in ["none-1-0", "zstd-2-1", "delta"] {
        cases.push((
            declaration("dm.parquet"),
            crate::support::parquet_files::file(name),
        ));
    }
    let mut files =
        std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sas"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".xpt") || name.ends_with(".sas7bdat"))
            .collect::<Vec<_>>();
    files.sort();
    cases.extend(files.iter().map(|name| (declaration(name), sas(name))));

    let mut decoded = 0;
    for (source, bytes) in cases {
        let source = SourceDeclaration {
            ordinal: Some("RECORD".into()),
            ..source
        };
        // A file the reader refuses for its records is the next test's.
        if let Ok(schema) = whole(&source, &bytes) {
            decoded += 1;
            assert_eq!(header(&source, &bytes).unwrap(), schema, "{}", source.path);
        }
    }
    // Eight text and Parquet files, and more than half of the SAS ones.
    assert!(decoded > 8 + files.len() / 2, "{decoded} files decoded");
}

/// The start of a file is enough once it holds more than the header needs:
/// every longer start ends the header at the same byte, and every shorter one
/// may go on. No start that is asked about ends within a byte order mark's
/// three bytes.
#[test]
fn a_header_ends_at_the_same_byte_of_every_start_that_reaches_past_it() {
    let positional = |skip| SourceDeclaration {
        fixed_width: Some(FixedWidth {
            skip,
            fields: vec![],
        }),
        ..declaration("dm.csv")
    };
    let line = format!("{DATASET_JSON}}}\n");
    let cases: [(SourceDeclaration, Vec<u8>, usize); 9] = [
        (declaration("dm.csv"), b"ID,AGE\nS1,30\n".to_vec(), 7),
        (declaration("dm.csv"), b"ID,AGE\r\nS1,30\r\n".to_vec(), 8),
        // A line feed inside a quoted name does not end the header.
        (declaration("dm.csv"), b"\"I\nD\",AGE\nS1,30\n".to_vec(), 10),
        (declaration("dm.csv"), b"ID,AGE".to_vec(), 6),
        // The skipped lines, after a byte order mark or none.
        (positional(1), b"title\nS1 30\n".to_vec(), 6),
        (positional(0), "\u{feff}S1 30\n".into(), 3),
        (
            declaration("dm.ndjson"),
            format!("{line}[\"S1\",30,null]\n").into_bytes(),
            line.len(),
        ),
        // What these formats' readers check runs to the file's end.
        (declaration("dm.json"), b"{\n}\n".to_vec(), 4),
        (declaration("dm.parquet"), b"PAR1\nPAR1".to_vec(), 9),
    ];
    for (source, bytes, end) in cases {
        for length in 3..=bytes.len() {
            assert_eq!(
                header_end(&source, &bytes[..length], SourceInterpretation::Ordinary),
                end.min(length),
                "{} of {:?}",
                length,
                String::from_utf8_lossy(&bytes),
            );
        }
    }
}

/// What a file's records get wrong, only a read of them finds.
#[test]
fn a_header_is_read_past_no_record() {
    for (source, bytes) in [
        (
            SourceDeclaration {
                types: vec![("AGE".into(), ColumnType::Int)],
                ..declaration("dm.csv")
            },
            b"ID,AGE\nS1,thirty\n".to_vec(),
        ),
        (declaration("dm.csv"), b"ID,AGE\nS1\n".to_vec()),
        (
            declaration("dm.json"),
            format!("{DATASET_JSON},\"rows\":[[\"S1\",\"thirty\",null]]}}\n").into_bytes(),
        ),
        (
            declaration("dm.ndjson"),
            format!("{DATASET_JSON}}}\n[\"S1\"]\n").into_bytes(),
        ),
        (
            SourceDeclaration {
                types: vec![("NUM".into(), ColumnType::Int)],
                ..declaration("fractional.xpt")
            },
            sas("fractional.xpt"),
        ),
    ] {
        whole(&source, &bytes).expect_err(&source.path);
        header(&source, &bytes).unwrap_or_else(|error| panic!("{}: {error:?}", source.path));
    }
}

/// What a header itself gets wrong is the one finding of either read.
#[test]
fn a_header_is_refused_as_the_whole_source_is() {
    let misdeclared = |name: &str| SourceDeclaration {
        types: vec![("NOT_STORED".into(), ColumnType::Str)],
        ..declaration(name)
    };
    for (source, bytes) in [
        (misdeclared("dm.csv"), b"ID,AGE\nS1,30\n".to_vec()),
        (declaration("dm.csv"), b"".to_vec()),
        (declaration("dm.csv"), b"ID,ID\nS1,S1\n".to_vec()),
        (declaration("dm.json"), b"[]".to_vec()),
        (
            misdeclared("dm.ndjson"),
            format!("{DATASET_JSON}}}\n[\"S1\",30,null]\n").into_bytes(),
        ),
        (declaration("dm.parquet"), b"PAR1".to_vec()),
        (misdeclared("v5.xpt"), sas("v5.xpt")),
        (misdeclared("datetime.sas7bdat"), sas("datetime.sas7bdat")),
        (declaration("v5.xpt"), b"not a transport file".to_vec()),
        (
            SourceDeclaration {
                ordinal: Some("AGE".into()),
                ..declaration("dm.csv")
            },
            b"ID,AGE\nS1,30\n".to_vec(),
        ),
    ] {
        assert_eq!(
            format!("{:?}", header(&source, &bytes).expect_err(&source.path)),
            format!("{:?}", whole(&source, &bytes).expect_err(&source.path)),
            "{}",
            source.path
        );
    }
}
