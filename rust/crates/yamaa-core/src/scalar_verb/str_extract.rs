//! `str_replace` shares the extraction declaration and its source binding; only
//! the bound expression differs.
use super::*;
use crate::text_extract::AdmissionError;

/// Without `rows` a declared column or stored field it reads must be text,
/// and only then is its pattern and group checked.
pub(super) fn preflight(
    spec: &Spec,
    e: ExprId,
    declared: &dyn Fn(&str) -> Option<ColumnType>,
    rows: bool,
) -> Result<Vec<Diagnostic>, Refusal> {
    let operation = from_tree(spec, e)?;
    let search = match &operation.kind {
        Kind::StrExtract(operation) => operation,
        Kind::StrReplace(operation) => operation.search(),
        _ => return Err(Refusal::Internal),
    };
    let kind = (!rows).then(|| declared(search.source())).flatten();
    Ok(match kind {
        Some(kind) if kind != ColumnType::Str => vec![search.input_diagnostic(kind.name())],
        Some(_) => search
            .declaration_diagnostic()
            .cloned()
            .into_iter()
            .collect(),
        None => Vec::new(),
    })
}

pub(super) fn from_tree(spec: &Spec, e: ExprId) -> Result<Operation, Refusal> {
    let ExprKind::Scalar {
        op,
        operands,
        handlers,
    } = &spec.expr(e).kind
    else {
        return Err(Refusal::Internal);
    };
    let source = operand_name(spec, operands, Slot::Source).ok_or(Refusal::Internal)?;
    let path = path(spec, e);
    let missing = handler(spec, handlers.missing.as_ref())?;
    let kind = match op {
        ScalarOp::StrExtract { pattern, group } => StringExtract::new(
            source.into(),
            path.clone(),
            pattern.clone(),
            group.clone(),
            missing,
            handler(spec, handlers.no_match.as_ref())?,
        )
        .map(Kind::StrExtract),
        ScalarOp::StrReplace {
            pattern,
            replacement,
        } => StringReplace::new(
            source.into(),
            path.clone(),
            pattern.clone(),
            replacement.clone(),
            missing,
        )
        .map(Kind::StrReplace),
        _ => return Err(Refusal::Internal),
    }
    .map_err(|error| admission_error(error, &path))?;
    Ok(Operation {
        operands: vec![Operand::name(source, format!("{path}.source"))],
        kind,
    })
}
fn admission_error(error: AdmissionError, path: &str) -> Refusal {
    match error {
        AdmissionError::Shape => Refusal::Internal,
        AdmissionError::Regex(crate::portable_regex::CompileError::Limit { resource, limit }) => {
            Refusal::Pattern {
                resource,
                limit,
                path: format!("{path}.pattern"),
            }
        }
        // An invalid pattern is a deferred finding, never an admission error.
        AdmissionError::Regex(crate::portable_regex::CompileError::Invalid { .. }) => {
            Refusal::Internal
        }
    }
}
