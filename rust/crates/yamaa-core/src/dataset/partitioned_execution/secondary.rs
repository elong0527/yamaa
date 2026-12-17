//! A partitioned run's failure on a record of another input (#5086): no
//! partitioning divides a secondary input, so the failing record keeps its
//! own position, which a whole-table run reports.
//!
//! The seam is `partitions::rebase` over `ExecutionError::Predicate`, whose
//! row no host diagnostic names: no benchmark or host fixture can tell a
//! moved row from a kept one.
use super::*;
use crate::dataset::{
    Intermediate, IntermediateSource, RelationPredicate, RowMode, RowTemplate, SecondarySource,
    SourceSchemas,
};

/// The filter reads only SEC's records, so a run that partitions its
/// driver records reads L whole in each partition.
fn secondary_filter() -> (DatasetPlan, Rows, Rows) {
    let integer = ColumnType::Int;
    let driver = schema(&[("K", integer)]);
    let other = schema(&[("K", integer), ("V", integer)]);
    let lookup = Intermediate {
        identifier: "L".into(),
        path: "intermediates[0]".into(),
        source: IntermediateSource::Input(0),
        keys: vec![IntermediateKey {
            source_column: 0,
            path: "intermediates[0].key[0]".into(),
            value: MatchValue::Variable(MatchRead::Output {
                column: 0,
                identifier: "K".into(),
            }),
        }],
        filter: Some(RelationPredicate::from(predicate(
            "V * 4611686018427387904 > 0",
            "intermediates[0].filter",
            vec![Bound {
                name: "V".into(),
                read: BoundRead::Source(1),
            }],
        ))),
        selection: None,
        nearest: None,
        pivot: None,
        range: None,
        columns: None,
        no_match: Some(Value::Missing),
        require_match: false,
        unique: Vec::new(),
        derivations: None,
        pending_schema: None,
        records: None,
    };
    let plan = DatasetPlan::new_with_intermediates(
        SourceSchemas {
            primary: driver.clone(),
            secondary: vec![SecondarySource {
                name: "SEC".into(),
                schema: other.clone(),
            }],
        },
        vec![lookup],
        schema(&[("K", integer), ("V", integer)]),
        vec![RowTemplate {
            mode: RowMode::Records,
            assignments: vec![
                assign(0, Expression::Source(0)),
                assign(
                    1,
                    Expression::Intermediate {
                        index: 0,
                        column: 1,
                    },
                ),
            ],
            filter: None,
        }],
        Vec::new(),
        vec![0],
        Vec::new(),
    );
    let input = Rows::new(driver, (1..=4).map(|k| vec![int(k)]).collect());
    let records = [(1, 1), (2, 1), (3, 2), (4, 1)];
    let secondary = Rows::new(
        other,
        records.iter().map(|&(k, v)| vec![int(k), int(v)]).collect(),
    );
    (plan, input, secondary)
}

/// SEC's third record, row 2, is where `V * 2^62` is 2^63, past the integer
/// range. The read of L in V's derivation counts its absences under its
/// `absent` handler (LOOKUP-24).
#[test]
fn a_filter_failing_on_another_inputs_record_names_its_own_row_over_any_partitions() {
    let (plan, input, secondary) = secondary_filter();
    let expected = ExecutionAttempt {
        result: Err(Box::new(ExecutionError::Predicate {
            source: Some(0),
            source_row: 2,
            error: crate::expression::EvaluationError {
                spec_path: "intermediates[0].filter".into(),
                expression: "V * 4611686018427387904 > 0".into(),
                route: vec![crate::expression::Step::Left],
                source_span: Some(crate::expression::SourceSpan { start: 0, end: 23 }),
                kind: crate::expression::ErrorKind::Condition(
                    crate::expression::Condition::Arithmetic(
                        crate::numeric::ArithmeticErrorKind::IntegerOverflow { value: 1 << 63 },
                    ),
                ),
            },
        })),
        handler_counts: vec![HandlerCount {
            spec_path: "columns.C1.derivation.absent".into(),
            handler: HandlerKind::Absent,
            count: 0,
        }],
        retained_verifications: Vec::new(),
        template_rows: Vec::new(),
    };
    assert_every_division(&plan, &input, &[&secondary], &expected);
}
