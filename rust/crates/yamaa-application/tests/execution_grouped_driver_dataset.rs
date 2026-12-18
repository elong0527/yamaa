#![cfg(feature = "yaml")]
//! A driver field read outside the groups of a grouped row template, and a
//! column read of an ungrouped driver beside another driver's groups.

/// Already data: `schema-rows-group-scope` states the CSV it saves.
#[test]
fn column_read_of_an_ungrouped_driver_ignores_another_drivers_groups() {
    crate::support::benchmarks::reproduce("schema-rows-group-scope");
}
