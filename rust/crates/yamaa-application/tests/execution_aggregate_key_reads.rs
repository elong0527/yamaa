#![cfg(feature = "yaml")]
//! A matched aggregate reads the current row through its match values, its
//! range value and its derive bindings (LOOKUP-5). The family's cases are
//! `tests/fixtures/diagnostics/aggregate_key_reads.json` (#3798).

/// Already data: `adam-adpp-carryover-exclusion`'s own files, run by
/// `support::benchmarks::reproduce`.
#[test]
fn without_row_templates_an_aggregate_key_reads_the_base_record() {
    crate::support::benchmarks::reproduce("adam-adpp-carryover-exclusion");
}
