#![cfg(feature = "yaml")]
//! A column-level derivation completed only for rows a named intermediate
//! drives (ROW-2).

/// Already data: `schema-intermediate-driver-columns`'s own expected output.
#[test]
fn columns_stated_once_complete_every_intermediate_driven_row() {
    crate::support::benchmarks::reproduce("schema-intermediate-driver-columns");
}
