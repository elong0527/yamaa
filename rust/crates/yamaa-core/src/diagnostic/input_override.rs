use super::{ConditionCode, Context, Diagnostic};
use crate::json::Value;

pub fn input_override(alias: &str, allowed: &[&str]) -> Option<Diagnostic> {
    if allowed.contains(&alias) {
        return None;
    }
    Some(Diagnostic::new(
        ConditionCode::InputOverrideAlias,
        vec![format!("inputs.{alias}")],
        Context::from([
            ("value".into(), Value::String(alias.into())),
            (
                "allowed".into(),
                Value::Array(
                    allowed
                        .iter()
                        .copied()
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .map(|name| Value::String(name.into()))
                        .collect(),
                ),
            ),
        ]),
    ))
}

#[derive(Clone, Copy, Debug)]
pub enum FrameCause<'a> {
    Stream {
        value: &'a str,
    },
    /// A column, by its name and its Arrow type as Arrow C++ spells it, or,
    /// with `record`, a value in that one-based record of the stream.
    Column {
        column: &'a str,
        arrow_type: &'a str,
        record: Option<(usize, &'a str)>,
    },
}

pub fn input_frame(alias: &str, code: &str, cause: FrameCause<'_>) -> Diagnostic {
    let mut context = Context::from([("code".into(), Value::String(code.into()))]);
    match cause {
        FrameCause::Stream { value } => {
            context.insert("value".into(), Value::String(value.into()));
        }
        FrameCause::Column {
            column,
            arrow_type,
            record,
        } => {
            context.insert("column".into(), Value::String(column.into()));
            context.insert("type".into(), Value::String(arrow_type.into()));
            if let Some((record, reason)) = record {
                context.insert("record".into(), Value::from(record));
                context.insert("reason".into(), Value::String(reason.into()));
            }
        }
    }
    Diagnostic::new(
        ConditionCode::InputFrameValue,
        vec![format!("inputs.{alias}")],
        context,
    )
}

/// The frame stands in for the declared dataset, so its declaration still
/// types it (INPUT-5).
pub fn input_frame_type(
    alias: &str,
    column: &str,
    declared: crate::value::ColumnType,
    found: crate::value::ColumnType,
) -> Diagnostic {
    Diagnostic::new(
        ConditionCode::InputFrameType,
        vec![format!("inputs.{alias}")],
        Context::from([
            ("column".into(), Value::String(column.into())),
            ("declared".into(), Value::String(declared.name().into())),
            ("found".into(), Value::String(found.name().into())),
        ]),
    )
}
