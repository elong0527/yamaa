use yamaa_core::{diagnostic::Diagnostic, json::Value};

/// Compare `issues` with `expected`, one authored row per issue, in order.
/// A row written without `source_span` and `operand_route` asserts their absence.
#[track_caller]
pub fn assert_issues(issues: &[Diagnostic], expected: &[Value], label: &str) {
    let actual = super::rows(issues);
    assert_eq!(
        Value::Array(actual.clone()),
        Value::Array(expected.to_vec()),
        "{label}: the issues are\n{}",
        rendered(&actual)
    );
}

fn rendered(rows: &[Value]) -> String {
    rows.iter()
        .map(yamaa_adapters::json_wire::encode)
        .collect::<Vec<_>>()
        .join("\n")
}
