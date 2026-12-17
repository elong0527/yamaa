//! Compile a column's value-level entries (SUB-12, SUB-13).
use super::*;
use crate::json::Value as V;
use crate::{
    ast,
    dataset::{Check, Verification, WhereClause},
    diagnostic::{ConditionCode as C, Diagnostic},
    project_terminology::Catalogue,
    specification_submission_document::SubmissionMode,
    submission_values::{self as values, Declared, Finding},
};
use std::collections::BTreeSet;

/// An `NE` or `NOTIN` term selects the rows that hold none of its values, a
/// missing value included, and an ordered term never selects one (SUB-12, D314).
pub(super) fn clause(
    entry: &ast::ValueLevel,
    output: &TableSchema,
    own: usize,
) -> Option<WhereClause> {
    let terms = entry
        .conditions
        .iter()
        .map(|condition| {
            let column = output
                .columns()
                .iter()
                .position(|column| column.name == condition.column.name)?;
            let kind = output.columns()[column].kind;
            let listed = condition.comparator.order().is_none();
            (column != own && listed == (kind == ColumnType::Str) && !condition.values.is_empty())
                .then(|| {
                    values::where_term(
                        column,
                        condition.comparator,
                        condition
                            .values
                            .iter()
                            .map(|value| value.text.clone())
                            .collect(),
                        kind,
                    )
                })
                .flatten()
        })
        .collect::<Option<Vec<_>>>()?;
    (!terms.is_empty()).then_some(WhereClause { terms })
}

fn diagnostic(column: &str, finding: &Finding<'_>) -> PreflightFinding {
    let text = |value: &str| V::String(value.into());
    let (code, paths, context) = match *finding {
        Finding::DuplicateId { id } => (
            C::SubmissionValueDuplicateId,
            vec![format!("{}.id", values::path(column, id))],
            vec![
                ("column", text(column)),
                ("entry", text(id)),
                ("identifier", text(id)),
            ],
        ),
        Finding::Where {
            id,
            column: where_column,
            ref fault,
        } => {
            let mut context = vec![
                ("column", text(column)),
                ("entry", text(id)),
                ("reason", text(fault.reason())),
            ];
            if let Some(refused) = fault.values() {
                let refused = refused.iter().map(|value| text(value)).collect();
                context.push(("values", V::Array(refused)));
            }
            if let Some(comparator) = fault.comparator() {
                context.push(("comparator", text(comparator)));
            }
            let path = match where_column {
                Some(where_column) => {
                    context.push(("where_column", text(where_column)));
                    format!("{}.where.{where_column}", values::path(column, id))
                }
                None => {
                    context.push(("where_column", V::Null));
                    format!("{}.where", values::path(column, id))
                }
            };
            (C::SubmissionValueWhereInvalid, vec![path], context)
        }
        Finding::Overlap { id, other } => (
            C::SubmissionValueOverlap,
            vec![
                format!("{}.where", values::path(column, other)),
                format!("{}.where", values::path(column, id)),
            ],
            vec![
                ("column", text(column)),
                ("entries", V::Array(vec![text(other), text(id)])),
            ],
        ),
    };
    PreflightFinding::Scalar(Diagnostic::new(
        code,
        paths,
        context
            .into_iter()
            .map(|(key, value)| (key.into(), value))
            .collect(),
    ))
}

fn codelist<'c>(catalogue: &'c Catalogue, column: &ast::Column) -> Option<BTreeSet<&'c str>> {
    let submission = column.submission.as_ref()?;
    values::admitted(
        catalogue,
        submission
            .metadata
            .codelist
            .as_ref()
            .map(|list| list.name.as_str()),
        submission
            .value_level
            .iter()
            .filter_map(|entry| entry.metadata.codelist.as_ref())
            .map(|list| list.name.as_str()),
    )
}

/// The checks follow the column's declared verifications and precede its
/// other metadata checks.
pub(super) fn admit(
    spec: &ast::Spec,
    output: &TableSchema,
    catalogue: Option<&Catalogue>,
    groups: &mut [verifications::Verifications],
    result: &mut Vec<PreflightFinding>,
) -> Result<(), PrepareError> {
    let carried = spec
        .output
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .collect::<BTreeSet<_>>();
    for (index, column) in spec.columns.iter().enumerate() {
        let name = output.columns()[index].name.as_str();
        let Some(submission) = column
            .submission
            .as_ref()
            .filter(|submission| !submission.value_level.is_empty())
        else {
            continue;
        };
        let entries = &submission.value_level;
        let clauses = entries.iter().map(values::clause).collect::<Vec<_>>();
        let written = entries
            .iter()
            .zip(&clauses)
            .map(|(entry, clause)| (entry.id.name.as_str(), clause));
        let findings = values::admit(written, name, SubmissionMode::Validated, |where_column| {
            let index = output
                .columns()
                .iter()
                .position(|column| column.name == where_column)?;
            Some(Declared {
                output: carried.contains(where_column),
                // Execution binds validated metadata, which omits no column
                // (DEFINE-30).
                omitted: false,
                kind: output.columns()[index].kind,
                codelist: catalogue.and_then(|catalogue| codelist(catalogue, &spec.columns[index])),
            })
        });
        if !findings.is_empty() {
            result.extend(findings.iter().map(|finding| diagnostic(name, finding)));
            continue;
        }
        let compiled = entries
            .iter()
            .map(|entry| clause(entry, output, index).map(|clause| (entry.id.name.clone(), clause)))
            .collect::<Option<Vec<_>>>()
            .ok_or(PrepareError::Internal)?;
        groups[index].append_metadata(Verification {
            path: format!("{}.value_level", spec.cite(submission.meta)),
            check: Check::ValueEntries(compiled.clone()),
        });
        for (entry, (id, clause)) in entries.iter().zip(compiled) {
            let path = spec.cite(entry.meta);
            groups[index].warning_paths.push(path.clone());
            groups[index].append_metadata(Verification {
                path,
                check: Check::ValueEntryMatch { id, clause },
            });
        }
    }
    Ok(())
}
