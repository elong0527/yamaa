#![cfg(feature = "yaml")]
//! A column-level derivation completes the rows of every row template that
//! leaves the column to the column phase, each row from the record that built
//! it (#2829), binding once for each driver those templates read (LOOKUP-1).

/// Already data: `schema-column-default-own-record`'s own expected output.
#[test]
fn each_driver_reads_its_own_record_as_its_benchmark_states() {
    crate::support::benchmarks::reproduce("schema-column-default-own-record");
}
