#![cfg(feature = "yaml")]
//! A column-level window over the rows of several row templates (WINDOW-11).
//! Its refusals, which `check` decides from the declarations as `domain`
//! does (NAME-3, NAME-4), are cases of
//! `tests/fixtures/diagnostics/window_drivers.json`.

/// Already data: `adam-advs-windows` builds column windows over the rows of
/// two drivers.
#[test]
fn a_column_window_over_two_drivers_rows_reproduces_its_benchmark() {
    crate::support::benchmarks::reproduce("adam-advs-windows");
}
