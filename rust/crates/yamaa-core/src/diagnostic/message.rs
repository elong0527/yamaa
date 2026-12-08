//! Messages rendered from the condition registry (P-MSG-1).
//!
//! `yaml/conditions.yaml` holds one message template per condition, and the
//! table generated from it sits beside this registry. A template is text with
//! placeholders: `{spec_path}` is the record's first spec path, any other
//! `{key}` is the context value of that key, and `{{` and `}}` are literal
//! braces. A variant replaces the template when the record holds its key
//! with a value that is neither null nor an empty list, or, when the variant
//! names a value it `equals`, with that text, and, when the variant lists
//! rules, the record's rule is one of them. Text renders as written, a number as its exact token, a Boolean as
//! `true` or `false`, null as `null`, a list as its items joined with `, ` (an
//! item that is itself a list or an object as canonical JSON), and an object
//! as canonical JSON. `{key:quoted}` prints each value as a value rather than
//! as prose: text as a JSON string, in double quotes, and a list as its items
//! joined with `, `, each item as canonical JSON, so a permitted `none` reads
//! `"none"`. Every cause of a condition records each key its
//! template names, which the tests that reach every cause check; at run time
//! a key a record lacks renders as `null`, the way a missing value does.

use super::{ConditionCode, Diagnostic};
use crate::json::Value;

/// A placeholder of a cause's message that its record does not fill.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the {condition} message names {key}, which the record does not hold")]
pub struct UnresolvedPlaceholder {
    pub condition: &'static str,
    pub key: String,
}

/// The registered message template of a condition, or `None` for a name the
/// registry does not hold.
pub fn template(condition: &str) -> Option<&'static str> {
    let table = super::message_templates::TEMPLATES;
    table
        .binary_search_by(|(name, _)| (*name).cmp(condition))
        .ok()
        .map(|index| table[index].1)
}

impl ConditionCode {
    /// The message template of the cause's condition. Every condition the
    /// core registry names is registered with a message, which the tests
    /// check; the condition's own name stands in for a missing one.
    pub fn template(self) -> &'static str {
        let condition = self.definition().condition;
        template(condition).unwrap_or(condition)
    }
}

impl Diagnostic {
    /// The record's message: its condition's template with each placeholder
    /// replaced by the record's value.
    pub fn message(&self) -> String {
        render(self, false).unwrap_or_default()
    }

    /// The record's message, or the first placeholder it does not fill.
    pub fn checked_message(&self) -> Result<String, UnresolvedPlaceholder> {
        render(self, true)
    }
}

fn render(diagnostic: &Diagnostic, strict: bool) -> Result<String, UnresolvedPlaceholder> {
    let template = super::message_templates::VARIANTS
        .iter()
        .find(|(condition, key, equals, rules, _)| {
            let definition = diagnostic.definition();
            *condition == definition.condition
                && (rules.is_empty() || definition.rule.is_some_and(|rule| rules.contains(&rule)))
                && diagnostic
                    .context
                    .get(*key)
                    .is_some_and(|value| match equals {
                        Some(text) => matches!(value, Value::String(held) if held == text),
                        None => selects(value),
                    })
        })
        .map_or_else(
            || diagnostic.code.template(),
            |(_, _, _, _, template)| *template,
        );
    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if let Some(after) = tail.strip_prefix("{{") {
            out.push('{');
            rest = after;
        } else if let Some(after) = tail.strip_prefix("}}") {
            out.push('}');
            rest = after;
        } else if let Some(close) = tail.strip_prefix('{').and_then(|body| body.find('}')) {
            let (key, quoted) = match tail[1..=close].strip_suffix(":quoted") {
                Some(key) => (key, true),
                None => (&tail[1..=close], false),
            };
            let filled = if key == "spec_path" {
                diagnostic.spec_paths.first().map(|path| out.push_str(path))
            } else {
                diagnostic.context.get(key).map(|value| {
                    if quoted {
                        write_quoted(value, &mut out);
                    } else {
                        write_value(value, &mut out);
                    }
                })
            };
            if filled.is_none() {
                if strict {
                    return Err(UnresolvedPlaceholder {
                        condition: diagnostic.definition().condition,
                        key: key.into(),
                    });
                }
                out.push_str("null");
            }
            rest = &tail[close + 2..];
        } else {
            // The registry admits no stray brace; one renders as written.
            out.push_str(&tail[..1]);
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// Whether a context value selects the variant its key names: null and an
/// empty list hold nothing for the variant to print, so the record keeps the
/// next message that applies.
fn selects(value: &Value) -> bool {
    !matches!(value, Value::Null) && !matches!(value, Value::Array(items) if items.is_empty())
}

/// A context value as message text.
fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::String(text) => out.push_str(text),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                match item {
                    Value::Array(_) | Value::Object(_) => write_json(item, out),
                    scalar => write_value(scalar, out),
                }
            }
        }
        Value::Object(_) => write_json(value, out),
        scalar => write_json(scalar, out),
    }
}

/// A context value as values in message text: a list as its items joined
/// with `, `, and each item, or the value itself, as canonical JSON.
fn write_quoted(value: &Value, out: &mut String) {
    match value {
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_json(item, out);
            }
        }
        single => write_json(single, out),
    }
}

/// Canonical JSON text, as the issues table's `context` column writes it:
/// compact, members in key order, numbers as their exact tokens, and strings
/// escaping only quotes, backslashes and control characters.
fn write_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Number(number) => out.push_str(number.as_str()),
        Value::String(text) => write_json_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Value::Object(members) => {
            out.push('{');
            for (index, (key, member)) in members.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json_string(key, out);
                out.push(':');
                write_json(member, out);
            }
            out.push('}');
        }
    }
}

fn write_json_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            control if control < ' ' => {
                out.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{diagnostic::Severity, json::Number};

    fn record(code: ConditionCode, spec_paths: &[&str], context: &[(&str, Value)]) -> Diagnostic {
        Diagnostic::new(
            code,
            spec_paths.iter().map(|path| (*path).into()).collect(),
            context
                .iter()
                .map(|(key, value)| ((*key).into(), value.clone()))
                .collect(),
        )
    }
    fn text(value: &str) -> Value {
        Value::String(value.into())
    }
    fn number(token: &str) -> Value {
        Value::Number(token.parse::<Number>().unwrap())
    }

    /// The table lists every registered condition once, in byte order, so
    /// the binary search finds each one.
    #[test]
    fn the_table_is_sorted_and_unique() {
        let table = super::super::message_templates::TEMPLATES;
        assert!(table.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for (condition, message) in table {
            assert_eq!(template(condition), Some(*message));
        }
        assert_eq!(template("not_a_condition"), None);
        // A variant's rules are rules of its condition's causes.
        for (condition, key, _, rules, _) in super::super::message_templates::VARIANTS {
            for rule in *rules {
                assert!(
                    super::super::CONDITIONS.iter().any(|code| {
                        let definition = code.definition();
                        definition.condition == *condition && definition.rule == Some(*rule)
                    }),
                    "the {condition} variant on {key} lists {rule}"
                );
            }
        }
    }

    /// Every cause renders from a template of its own condition, and every
    /// template is well formed: one clause in lower case or opening with a
    /// placeholder, ASCII, no final period, `{key}` names and doubled braces.
    #[test]
    fn every_cause_has_a_well_formed_template() {
        for code in super::super::CONDITIONS {
            let template = code.template();
            assert!(!template.is_empty(), "{code:?} has no message");
            assert!(template.bytes().all(|byte| (b' '..=b'~').contains(&byte)));
            let first = template.as_bytes()[0];
            assert!(first.is_ascii_lowercase() || first == b'{' && !template.starts_with("{{"));
            assert!(!template.ends_with('.'));
            let mut rest = template;
            while let Some(at) = rest.find(['{', '}']) {
                let tail = &rest[at..];
                if tail.starts_with("{{") || tail.starts_with("}}") {
                    rest = &tail[2..];
                    continue;
                }
                let close = tail.find('}').expect("a placeholder closes");
                let key = &tail[1..close];
                assert!(
                    tail.starts_with('{')
                        && key.starts_with(|c: char| c.is_ascii_lowercase())
                        && key
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                    "{code:?} template {template:?}"
                );
                rest = &tail[close + 1..];
            }
            assert_eq!(code.severity(), Severity::Error);
        }
    }

    /// Seam: variant selection, which the diagnostic replay does not reach
    /// because it compares no message. A record holding its condition's
    /// variant key takes the variant, and one without keeps the default
    /// (`yaml/conditions.yaml`): `missing_input` on `template_filter`
    /// (COLUMN-9), `unsupported_operation` on `hint` (ROW-2),
    /// `engine_rejected` on `actual` and then `limit` (LIMIT-1),
    /// `incompatible_input_type` on `hint` and then `left_type` (FORMULA-5)
    /// and on `convert_to` (TEXT-1), `invalid_operation_count` on `hint`
    /// (SCHEMA-7), `prohibited_function` on `hint` (FORMULA-13),
    /// `invalid_field_type` on `hint` (SCHEMA-12), `unknown_field` on
    /// `hint` (LOOKUP-7), `missing_derivation` on `rows` (SPEC-5, not SPEC-4)
    /// and `key_dependency` on `dependency` (COLUMN-7, not at a record read);
    /// `qualified_identifier` (FORMULA-9) has no variant.
    #[test]
    fn a_variant_replaces_the_default_message_when_its_key_is_present() {
        let template = ["rows.matched_only.derivations.TAGGED.str_template"];
        let variable = ("variable", text("LK.LBL"));
        let column = ["columns.R.derivation.source"];
        let operation = ("operation", text("intermediate_driver_column_read"));
        let columns = ["columns"];
        let limit = vec![
            ("step", text("prepare")),
            ("code", text("compiler_limit")),
            ("resource", text("columns")),
            ("limit", number("1024")),
        ];
        let when = ["columns.P.derivation.case[0].when"];
        let otherwise = ["columns.N.derivation.case[1].otherwise"];
        let operations = vec![("registry", text("expressions")), ("count", number("2"))];
        let source = ["columns.V.derivation.first_available.sources[1]"];
        let placeholder = ["columns.P.derivation.str_template.template"];
        let text_input = vec![
            ("source", text("H")),
            ("expected", text("str")),
            ("actual", text("float")),
        ];
        let filter = ["intermediates.FIRST.filter"];
        let arithmetic = ["columns.P.derivation"];
        let amount = ["columns.AMT.derivation"];
        let key = ["columns.ID.derivation"];
        for (code, path, context, expected) in [
            (
                ConditionCode::ApplicationRejected,
                &columns,
                limit.clone(),
                "the engine refused the operation in its prepare step: compiler_limit: columns is above the limit of 1024",
            ),
            (
                ConditionCode::ApplicationRejected,
                &columns,
                [limit.clone(), vec![("actual", number("1025"))]].concat(),
                "the engine refused the operation in its prepare step: compiler_limit: columns is 1025, above the limit of 1024",
            ),
            (
                ConditionCode::PredicateIncompatiblePair,
                &when,
                vec![("actual", text("int"))],
                "columns.P.derivation.case[0].when reads a value of type int, which it does not accept",
            ),
            (
                ConditionCode::PredicateIncompatiblePair,
                &when,
                vec![
                    ("actual", text("int")),
                    ("left_type", text("str")),
                    ("right_type", text("int")),
                ],
                "columns.P.derivation.case[0].when compares a value of type str with a value of type int, which cannot be compared",
            ),
            (
                ConditionCode::PredicateIncompatiblePair,
                &when,
                vec![
                    ("actual", text("int")),
                    (
                        "hint",
                        text("X.N is str because input X declares no type for N in input.X.types"),
                    ),
                    ("left_type", text("str")),
                    ("right_type", text("int")),
                ],
                "columns.P.derivation.case[0].when compares a value of type str with a value of type int, which cannot be compared (X.N is str because input X declares no type for N in input.X.types)",
            ),
            (
                ConditionCode::SchemaInvalidOperationCount,
                &otherwise,
                operations.clone(),
                "the expressions entry declares 2 operations instead of exactly one",
            ),
            (
                ConditionCode::SchemaInvalidOperationCount,
                &otherwise,
                [
                    operations.clone(),
                    vec![(
                        "hint",
                        text("value and unconvertible are a result wrapper, not operations; write them on the derivation, around its whole expression"),
                    )],
                ]
                .concat(),
                "the expressions entry declares 2 operations instead of exactly one (value and unconvertible are a result wrapper, not operations; write them on the derivation, around its whole expression)",
            ),
            (
                ConditionCode::TemplateMissing,
                &template,
                vec![variable.clone()],
                "the string template reads LK.LBL, which is missing",
            ),
            (
                ConditionCode::TemplateMissing,
                &template,
                vec![
                    variable.clone(),
                    ("template_filter", text("rows.matched_only.filter")),
                ],
                "the string template reads LK.LBL, which is missing, and rows.matched_only.filter runs only after the row's derivations, so it cannot discard the row first",
            ),
            (
                ConditionCode::ApplicationUnsupported,
                &column,
                vec![operation.clone()],
                "intermediate_driver_column_read is not supported by this engine",
            ),
            (
                ConditionCode::ApplicationUnsupported,
                &column,
                vec![
                    operation.clone(),
                    (
                        "hint",
                        text("derive the field into a column in each row template the intermediate drives, then read that column"),
                    ),
                ],
                "intermediate_driver_column_read is not supported by this engine (derive the field into a column in each row template the intermediate drives, then read that column)",
            ),
            (
                ConditionCode::ExpressionProhibitedFunction,
                &when,
                vec![("function", text("UPPER"))],
                "function UPPER is not allowed here",
            ),
            (
                ConditionCode::ExpressionProhibitedFunction,
                &when,
                vec![
                    ("function", text("UPPER")),
                    (
                        "hint",
                        text("use the str_case expression with to: upper in a derivation, and read the value it derives here; str_case changes ASCII letters only"),
                    ),
                ],
                "function UPPER is not allowed here (use the str_case expression with to: upper in a derivation, and read the value it derives here; str_case changes ASCII letters only)",
            ),
            (
                ConditionCode::SchemaInvalidFieldType,
                &source,
                vec![("expected", text("filtered_source"))],
                "columns.V.derivation.first_available.sources[1] has a value of the wrong type or form (expected filtered_source)",
            ),
            (
                ConditionCode::SchemaInvalidFieldType,
                &source,
                vec![
                    ("expected", text("filtered_source")),
                    (
                        "hint",
                        text("a source names a variable, so write the constant as missing: 0 beside sources"),
                    ),
                ],
                "columns.V.derivation.first_available.sources[1] has a value of the wrong type or form (expected filtered_source; a source names a variable, so write the constant as missing: 0 beside sources)",
            ),
            (
                ConditionCode::StrCaseInput,
                &placeholder,
                text_input.clone(),
                "columns.P.derivation.str_template.template reads a value of type float, which it does not accept",
            ),
            (
                ConditionCode::StrCaseInput,
                &placeholder,
                [text_input.clone(), vec![("convert_to", text("str"))]].concat(),
                "columns.P.derivation.str_template.template reads a value of type float, which it does not accept (derive H with type: str first, and read the derived value here)",
            ),
            (
                ConditionCode::LookupSelectionReference,
                &filter,
                vec![("identifier", text("QUAL.Q"))],
                "QUAL.Q is not a known field or reference at intermediates.FIRST.filter",
            ),
            (
                ConditionCode::LookupSelectionReference,
                &filter,
                vec![
                    ("identifier", text("QUAL.Q")),
                    (
                        "hint",
                        text("a filter does not read intermediate QUAL; read QUAL.Q in the derivations of FIRST, and filter on that derivation qualified by Y"),
                    ),
                ],
                "QUAL.Q is not a known field or reference at intermediates.FIRST.filter (a filter does not read intermediate QUAL; read QUAL.Q in the derivations of FIRST, and filter on that derivation qualified by Y)",
            ),
            (
                ConditionCode::QualifiedNumericReference,
                &arithmetic,
                vec![
                    ("expr", text("(X.D - 1) * 24")),
                    ("identifier", text("X.D")),
                ],
                "(X.D - 1) * 24 reads the qualified name X.D, which is not visible there; bind X.D to a column first and read that column",
            ),
            (
                ConditionCode::PreflightMissingDerivation,
                &amount,
                vec![("column", text("AMT"))],
                "no derivation gives column AMT its value",
            ),
            (
                ConditionCode::PreflightMissingRowDerivation,
                &amount,
                vec![
                    ("column", text("AMT")),
                    ("rows", Value::Array(vec![text("sample"), text("visit")])),
                ],
                "no derivation gives column AMT its value in row templates sample, visit; a column a template does not use is derived null there or on the column",
            ),
            (
                ConditionCode::ColumnKeyRecordRead,
                &key,
                vec![("column", text("ID")), ("operation", text("aggregate"))],
                "key column ID is not computed from one base record and earlier keys",
            ),
            (
                ConditionCode::ColumnKeyDependency,
                &key,
                vec![("column", text("ID")), ("dependency", text("USUBJID"))],
                "key column ID reads USUBJID, which is not a key declared before it; without row templates a key reads only its base record and the keys before it",
            ),
        ] {
            let issue = record(code, path, &context);
            assert_eq!(issue.checked_message().unwrap(), expected, "{context:?}");
        }
    }

    /// Seam: variant selection by what a key holds, which the diagnostic
    /// replay does not reach because it compares no message. A key whose
    /// value is null or an empty list selects nothing
    /// (`yaml/conditions.yaml`): `runtime_artifact_mismatch` (FUNC-3) on
    /// `actual` and then `expected`. `value_not_permitted` takes `permitted`
    /// (SCHEMA-12), each permitted value quoted (`{permitted:quoted}`), and prints a composer's `detail` only under the rules its
    /// variant lists: a value-level DEFINE-25 finding prints it, while a
    /// value-level SUB-10 finding with the same keys, whose `detail` repeats
    /// the column's name, keeps the default. `prohibited_construct` on a
    /// source read says to delete the field, keeping a LOOKUP-10 `hint`
    /// that the `hint` variant would otherwise print alone. A refused frame
    /// value (SCHEMA-12) takes the variant its `reason` equals, one for each
    /// cause the registry words, and a reason no variant words takes the
    /// `record` fallback. `conversion_failed` names a returned constant's
    /// `value` only under VALUE-24, where a result type carries none, and a
    /// run's conversion failure with the same keys keeps the default.
    /// `missing_required_field` names the field's own path as missing, while
    /// a cause whose path is the field's owner says that owner lacks its
    /// `field`: TIME-10 always, and DEFINE-4 and DEFINE-32 only for the
    /// `field` values whose variants they list. `source_encoding_required`
    /// (SAS-2) says an input declares an encoding its profile does not read
    /// where its `cause` is `declared_on_another_profile`, and a Transport
    /// input that declares none keeps the default.
    #[test]
    fn a_variant_is_chosen_by_what_its_key_holds() {
        let lock = ["environments.python.lock"];
        let lock_facts = vec![
            ("package", text("yamaa")),
            ("lock", text("python/uv.lock")),
            ("reason", text("version_mismatch")),
        ];
        let mode = ["submission.mode"];
        let key_field = ["intermediates.SETTINGS.key"];
        let class = ["submission.class"];
        let entry = ["columns.AVAL.submission.value_level.X.mandatory"];
        let entry_facts = vec![("column", text("AVAL")), ("entry", text("X"))];
        let order = ["columns.V.derivation.value.source.order_by"];
        let absent = ["columns.V.derivation.value.source.absent"];
        let constant = ["columns.LOWERDT.derivation.first_available.missing"];
        let column = ["columns.LOWERDT"];
        let selection = vec![
            ("identifier", text("SRC.V")),
            ("construct", text("order_by")),
            (
                "hint",
                text("a named intermediate over the input, or a window, selects among a subject's records"),
            ),
        ];
        let frame = ["inputs.SRC"];
        let encoding = ["input.SRC.encoding"];
        let frame_value = |column: &str, kind: &str, reason: &str| {
            vec![
                (
                    "code",
                    text(if reason == "encoding" {
                        "text"
                    } else {
                        "temporal"
                    }),
                ),
                ("column", text(column)),
                ("type", text(kind)),
                ("record", number("2")),
                ("reason", text(reason)),
            ]
        };
        for (code, path, context, expected) in [
            (
                ConditionCode::InputFrameValue,
                &frame,
                frame_value("S", "string", "encoding"),
                "column S of inputs.SRC holds a string value in record 2 whose bytes are not UTF-8 text; encode the column as UTF-8",
            ),
            (
                ConditionCode::InputFrameValue,
                &frame,
                frame_value("WHEN", "timestamp[ms]", "fraction"),
                "column WHEN of inputs.SRC holds a timestamp[ms] value in record 2 with a fraction of a second; round the column to whole seconds",
            ),
            (
                ConditionCode::InputFrameValue,
                &frame,
                frame_value("AT", "time64[us]", "day"),
                "column AT of inputs.SRC holds a time64[us] value in record 2 outside the day from 00:00:00 to 23:59:59; keep each time within one day",
            ),
            (
                ConditionCode::InputFrameValue,
                &frame,
                frame_value("DAY", "date32[day]", "calendar"),
                "column DAY of inputs.SRC holds a date32[day] value in record 2 outside the years 1 to 9999; keep each date and datetime within those years",
            ),
            (
                ConditionCode::InputFrameValue,
                &frame,
                frame_value("WHEN", "timestamp[s]", "other"),
                "column WHEN of inputs.SRC holds a timestamp[s] value in record 2 that is not UTF-8 text, a whole second, a time within one day, or a date or datetime within the years 1 to 9999",
            ),
            (
                ConditionCode::ProjectLockMismatch,
                &lock,
                [lock_facts.clone(), vec![("expected", Value::Array(vec![text("0.8.0")])), ("actual", text("0.9.0"))]].concat(),
                "the installed package yamaa is version 0.9.0, but the lock python/uv.lock pins 0.8.0 (version_mismatch)",
            ),
            (
                ConditionCode::ProjectLockMismatch,
                &lock,
                [lock_facts.clone(), vec![("expected", Value::Array(vec![text("0.8.0")])), ("actual", Value::Null)]].concat(),
                "the installed package yamaa does not match the lock python/uv.lock, which pins 0.8.0 (version_mismatch)",
            ),
            (
                ConditionCode::ProjectLockMismatch,
                &lock,
                [lock_facts.clone(), vec![("expected", Value::Array(Vec::new())), ("actual", Value::Null)]].concat(),
                "the lock python/uv.lock does not pin a version of the installed package yamaa (version_mismatch)",
            ),
            (
                ConditionCode::SchemaDescriptorValueNotPermitted,
                &mode,
                vec![
                    ("value", text("historical")),
                    ("permitted", Value::Array(vec![text("validated"), text("reproduced")])),
                ],
                "submission.mode has the value historical, which is not permitted (it admits \"validated\", \"reproduced\")",
            ),
            (
                ConditionCode::SchemaDescriptorValueNotPermitted,
                &key_field,
                vec![("value", text("PHASE")), ("permitted", Value::Array(vec![text("none")]))],
                "intermediates.SETTINGS.key has the value PHASE, which is not permitted (it admits \"none\")",
            ),
            (
                ConditionCode::SubmissionClassFamily,
                &class,
                vec![("detail", text("FINDINGS")), ("value", text("FINDINGS")), ("model", text("ADaM"))],
                "submission.class has the value FINDINGS, which is not permitted",
            ),
            (
                ConditionCode::SubmissionKeyMandatory,
                &entry,
                [entry_facts.clone(), vec![("detail", text("AVAL")), ("value", Value::Bool(false))]].concat(),
                "columns.AVAL.submission.value_level.X.mandatory has the value false, which is not permitted",
            ),
            (
                ConditionCode::SubmissionXmlInvalid,
                &entry,
                [
                    entry_facts.clone(),
                    vec![
                        ("detail", text("schema_violation: reproduced entry oid requires mode reproduced")),
                        ("value", text("AVAL")),
                    ],
                ]
                .concat(),
                "columns.AVAL.submission.value_level.X.mandatory is refused for AVAL: schema_violation: reproduced entry oid requires mode reproduced",
            ),
            (
                ConditionCode::SubmissionXmlInvalid,
                &mode,
                vec![
                    ("detail", text("schema_violation: reproduced order requires mode reproduced")),
                    ("value", text("SAFFL")),
                ],
                "submission.mode is refused for SAFFL: schema_violation: reproduced order requires mode reproduced",
            ),
            (
                ConditionCode::SourceSelectionScope,
                &order,
                selection.clone(),
                "order_by is written on the source read of SRC.V, which reads one value that is always there, so order_by changes nothing; delete it (a named intermediate over the input, or a window, selects among a subject's records)",
            ),
            (
                ConditionCode::SourceAbsenceScope,
                &absent,
                vec![("identifier", text("SRC.V")), ("construct", text("absent"))],
                "absent is written on the source read of SRC.V, which always finds a value, so absent changes nothing; delete it",
            ),
            (
                ConditionCode::ConversionResultType,
                &constant,
                vec![
                    ("from", text("str")),
                    ("to", text("date")),
                    ("value", text("DATE '1900-01-01'")),
                    ("hint", text("a value field holds a constant, not an expression; write '1900-01-01'")),
                ],
                "columns.LOWERDT.derivation.first_available.missing returns the constant \"DATE '1900-01-01'\", which can never convert to date (a value field holds a constant, not an expression; write '1900-01-01')",
            ),
            (
                ConditionCode::ConversionResultType,
                &constant,
                vec![("from", text("int")), ("to", text("date")), ("value", number("0"))],
                "columns.LOWERDT.derivation.first_available.missing returns the constant 0, which can never convert to date",
            ),
            (
                ConditionCode::ConversionResultType,
                &column,
                vec![("from", text("int")), ("to", text("date"))],
                "columns.LOWERDT gives a value that does not convert to date, or that leaves the range of date",
            ),
            (
                ConditionCode::ConversionTemporal,
                &column,
                vec![("from", text("str")), ("to", text("date")), ("value", text("DATE '1900-01-01'"))],
                "columns.LOWERDT gives a value that does not convert to date, or that leaves the range of date",
            ),
            (
                ConditionCode::SchemaMissingRequiredField,
                &["domain"],
                vec![("field", text("domain")), ("class", text("root_class"))],
                "the required field domain is missing",
            ),
            (
                ConditionCode::ImputeMonthWithoutDay,
                &["columns.ADT.derivation.impute"],
                vec![("field", text("day"))],
                "columns.ADT.derivation.impute lacks the field day, which it requires",
            ),
            (
                ConditionCode::SubmissionCdiscAliasMissing,
                &["codelists.NY"],
                vec![("field", text("alias"))],
                "codelists.NY lacks the field alias, which it requires",
            ),
            (
                ConditionCode::SubmissionTransportRequired,
                &["sdtm.transport"],
                vec![("field", text("transport"))],
                "the required field sdtm.transport is missing",
            ),
            (
                ConditionCode::AnalysisRequiredField,
                &["adam.analysis_results[0].displays[0].results[0].programming_code"],
                vec![("field", text("code"))],
                "adam.analysis_results[0].displays[0].results[0].programming_code lacks the field code, which it requires",
            ),
            (
                ConditionCode::AnalysisRequiredField,
                &["adam.analysis_results[0].displays[0].results[0].datasets"],
                vec![("field", text("variables"))],
                "adam.analysis_results[0].displays[0].results[0].datasets lacks the field variables, which it requires",
            ),
            (
                ConditionCode::AnalysisRequiredField,
                &["adam.analysis_results[0].displays[0].results"],
                vec![("field", text("results"))],
                "the required field adam.analysis_results[0].displays[0].results is missing",
            ),
            (
                ConditionCode::SourceAbsenceScope,
                &absent,
                vec![
                    ("identifier", text("TREATED.TRTSDT")),
                    ("construct", text("absent")),
                    ("intermediate", text("TREATED")),
                ],
                "absent is written on the source read of TREATED.TRTSDT, but the named intermediate TREATED answers its own absence; write absent on intermediates.TREATED instead",
            ),
            (
                ConditionCode::SasSourceEncoding,
                &encoding,
                vec![("dataset", text("SRC")), ("cause", text("declared_on_another_profile"))],
                "input SRC declares an encoding its profile does not read",
            ),
            (
                ConditionCode::SasSourceEncoding,
                &encoding,
                vec![("dataset", text("SRC"))],
                "input SRC must declare its encoding",
            ),
        ] {
            let issue = record(code, path, &context);
            assert_eq!(issue.checked_message().unwrap(), expected, "{context:?}");
        }
    }

    #[test]
    fn placeholders_take_the_record_values() {
        let forward = record(
            ConditionCode::ColumnForwardReference,
            &["columns.ASTDY.derivation"],
            &[("column", text("ASTDY")), ("dependency", text("TRTSDT"))],
        );
        assert_eq!(
            forward.checked_message().unwrap(),
            "column ASTDY reads TRTSDT, which is declared after it"
        );
        assert_eq!(forward.message(), forward.checked_message().unwrap());
        assert_eq!(forward.severity().as_str(), "error");
        // `{spec_path}` is the first spec path.
        let unknown = record(
            ConditionCode::SchemaUnknownField,
            &["columns.X.extra", "columns.Y"],
            &[
                ("field", text("extra")),
                ("class", text("column_class")),
                ("identifier", text("extra")),
            ],
        );
        assert_eq!(
            unknown.message(),
            "extra is not a known field or reference at columns.X.extra"
        );
    }

    #[test]
    fn values_render_by_kind() {
        // A list joins its items; numbers keep their exact tokens.
        let cycle = record(
            ConditionCode::ColumnDependencyCycle,
            &["columns.A.derivation"],
            &[("cycle", Value::Array(vec![text("A"), text("B"), text("A")]))],
        );
        assert_eq!(cycle.message(), "A, B, A form a dependency cycle");
        let overflow = record(
            ConditionCode::ImputationMonthRange,
            &["impute.month"],
            &[("month", number("99999999999999999999999"))],
        );
        assert_eq!(
            overflow.message(),
            "month 99999999999999999999999 is outside 1 to 12"
        );
        let mut out = String::new();
        for value in [
            Value::Null,
            Value::Bool(true),
            Value::Bool(false),
            number("-0.0"),
            number("1.5e300"),
        ] {
            write_value(&value, &mut out);
            out.push(' ');
        }
        assert_eq!(out, "null true false -0.0 1.5e300 ");
    }

    /// Objects, and lists inside lists, render as the canonical JSON text of
    /// the issues table's `context` column.
    #[test]
    fn objects_render_as_canonical_json() {
        let object = Value::Object(
            [
                (
                    "b".to_string(),
                    Value::Array(vec![Value::Null, number("2")]),
                ),
                ("a".to_string(), text("q\"\\\n\r\t\u{8}\u{c}\u{1}\u{7f}é🙂")),
                ("c".to_string(), Value::Object(Default::default())),
            ]
            .into_iter()
            .collect(),
        );
        let mut out = String::new();
        write_value(&object, &mut out);
        assert_eq!(
            out,
            "{\"a\":\"q\\\"\\\\\\n\\r\\t\\b\\f\\u0001\u{7f}é🙂\",\"b\":[null,2],\"c\":{}}"
        );
        let mut out = String::new();
        write_value(
            &Value::Array(vec![
                text("x"),
                Value::Array(vec![text("y"), number("1")]),
                object,
            ]),
            &mut out,
        );
        assert!(out.starts_with("x, [\"y\",1], {\"a\""), "{out}");
    }

    /// A record that lacks a key its template names fails the checked
    /// rendering, and renders the key as `null` otherwise.
    #[test]
    fn an_absent_key_is_reported_and_renders_as_null() {
        let gap = record(
            ConditionCode::ColumnForwardReference,
            &["columns.A.derivation"],
            &[("column", text("A"))],
        );
        assert_eq!(
            gap.checked_message(),
            Err(UnresolvedPlaceholder {
                condition: ConditionCode::ColumnForwardReference.definition().condition,
                key: "dependency".into(),
            })
        );
        assert_eq!(
            gap.message(),
            "column A reads null, which is declared after it"
        );
        let pathless = record(
            ConditionCode::SchemaUnknownField,
            &[],
            &[("identifier", text("extra"))],
        );
        assert_eq!(pathless.checked_message().unwrap_err().key, "spec_path");
    }
}
