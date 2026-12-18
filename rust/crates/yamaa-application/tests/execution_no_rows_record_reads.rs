#![cfg(feature = "yaml")]
//! Without row templates, each key is computed from one base record
//! (COLUMN-7). A key derived by a window gives each record its own row, so
//! every column then reads that one record (ROW-8). The family's cases are
//! `tests/fixtures/diagnostics/row_scopes.json` (#3798).

/// Already data: `schema-window-key-odm-records`' own files, run by
/// `support::benchmarks::reproduce`.
#[test]
fn a_window_key_gives_every_odm_record_its_own_item_group() {
    crate::support::benchmarks::reproduce("schema-window-key-odm-records");
}
