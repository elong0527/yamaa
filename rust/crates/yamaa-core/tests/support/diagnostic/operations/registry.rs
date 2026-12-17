//! The findings of single core entry points and of a project's environment.
use super::{bindings, codelist_source, column_type, language, text, value, value_type, File};
use crate::support::{
    diagnostic::json::Json,
    project_call_compiler::definition,
    roots::{Case, Definition, Parameter},
};
use yamaa_core::{
    application_issue::{self, Fault, Step},
    ast, conversion,
    dataset::{Check, NumericWidth, Rounding, WhereClause, WhereTerm},
    dataset_checks,
    diagnostic::Diagnostic,
    expression::{compile, Context},
    iso8601::Form,
    portable_regex::{CompileError, Pattern},
    project_environment::{self, Draft, LockKind, LockReference},
    project_environment_diagnostics, project_function,
    project_function_document::{Finding, Kind},
    resource::ResourceFailure,
    scalar_language,
    table::ValueRef,
};

pub(super) const FILES: &[File] = &[fixture!("environment.json"), fixture!("registry.json")];

pub(super) fn run(operation: &str, input: &Json) -> Option<Vec<Diagnostic>> {
    Some(match operation {
        "application_issue" => vec![application_issue(input)],
        "column_diagnostic" => column_diagnostic(input),
        "text_date_order" => text_date_order(input),
        "unchosen_selection" => unchosen_selection(input),
        "convert" => convert(input),
        "evaluate_number" => evaluate_number(input),
        "function_file_scalars" => function_file_scalars(input),
        "incomparable_sources" => incomparable_sources(input),
        "input_resource" => input_resource(input),
        "input_frame" => {
            use yamaa_core::diagnostic::FrameCause;
            input.closed(&[
                "alias", "code", "value", "column", "type", "record", "reason",
            ]);
            let cause = match input.get("value") {
                Some(value) => FrameCause::Stream {
                    value: value.text(),
                },
                None => FrameCause::Column {
                    column: text(input, "column"),
                    arrow_type: text(input, "type"),
                    record: input
                        .get("record")
                        .map(|record| (record.integer(), text(input, "reason"))),
                },
            };
            vec![yamaa_core::diagnostic::input_frame(
                text(input, "alias"),
                text(input, "code"),
                cause,
            )]
        }
        "input_frame_type" => {
            input.closed(&["alias", "column", "declared", "found"]);
            vec![yamaa_core::diagnostic::input_frame_type(
                text(input, "alias"),
                text(input, "column"),
                column_type(input.field("declared")),
                column_type(input.field("found")),
            )]
        }
        "input_override" => {
            input.closed(&["alias", "allowed"]);
            let allowed = input
                .field("allowed")
                .items()
                .iter()
                .map(Json::text)
                .collect::<Vec<_>>();
            yamaa_core::diagnostic::input_override(text(input, "alias"), &allowed)
                .into_iter()
                .collect()
        }
        "invalid_packaging_lock" => invalid_packaging_lock(input),
        "matches_pattern" => matches_pattern(input),
        "not_missing" => not_missing(input),
        "project_environment" => project_environment(input),
        "round_half_away_from_zero" => round_half_away_from_zero(input),
        "save_target" => save_target(input),
        _ => return None,
    })
}

fn application_issue(input: &Json) -> Diagnostic {
    match text(input, "issue") {
        "publication_failed" => {
            input.closed(&["issue", "target"]);
            application_issue::publication_failed(text(input, "target"))
        }
        "unsupported" => {
            input.closed(&["issue", "operation", "path"]);
            application_issue::unsupported(
                text(input, "operation"),
                input.get("path").map(Json::text),
            )
        }
        "rejected" => {
            input.closed(&["issue", "step", "code"]);
            let step = text(input, "step");
            let code = text(input, "code");
            application_issue::rejected(
                *Step::ALL
                    .iter()
                    .find(|known| known.as_str() == step)
                    .unwrap_or_else(|| panic!("no engine step {step:?}")),
                *Fault::ALL
                    .iter()
                    .find(|known| known.as_str() == code)
                    .unwrap_or_else(|| panic!("no engine fault {code:?}")),
            )
        }
        "lock_mismatch" => {
            input.closed(&["issue", "field", "context"]);
            application_issue::lock_mismatch(
                text(input, "field"),
                input
                    .field("context")
                    .members()
                    .iter()
                    .map(|(key, fact)| (key.clone(), fact.value()))
                    .collect(),
            )
        }
        other => panic!("no application issue {other:?}"),
    }
}

#[track_caller]
fn resource_failure(json: &Json) -> ResourceFailure {
    match json.text() {
        "missing" => ResourceFailure::Missing,
        "not_regular_file" => ResourceFailure::NotRegularFile,
        "uri_scheme" => ResourceFailure::UriScheme,
        "backslash" => ResourceFailure::Backslash,
        "empty_segment" => ResourceFailure::EmptySegment,
        "symlink" => ResourceFailure::Symlink,
        "content_changed" => ResourceFailure::ContentChanged,
        other => panic!("no resource failure {other:?}"),
    }
}

fn input_resource(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["failure", "dataset", "path"]);
    vec![resource_failure(input.field("failure"))
        .diagnostic(text(input, "dataset"), text(input, "path"))]
}

/// Any failure that is no walk's reports none.
fn save_target(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["failure", "field", "path"]);
    let field = match input.field("field") {
        Json::Null => None,
        field => Some(field.text()),
    };
    resource_failure(input.field("failure"))
        .target_diagnostic(field, text(input, "path"))
        .into_iter()
        .collect()
}

fn evaluate_number(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["expression", "path", "bindings"]);
    let plan = compile(
        text(input, "expression"),
        Context::Derivation,
        text(input, "path"),
    )
    .expect("a derivation that compiles");
    match plan.evaluate_number(&mut bindings(input.field("bindings"))) {
        Ok(_) => Vec::new(),
        Err(error) => vec![error.diagnostic().expect("a language condition")],
    }
}

fn convert(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["value", "to", "path"]);
    match conversion::convert(&value(input.field("value")), column_type(input.field("to"))) {
        Ok(_) => Vec::new(),
        Err(error) => vec![error.into_diagnostic(text(input, "path").into())],
    }
}

fn not_missing(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["values", "path", "column"]);
    let values = input
        .field("values")
        .items()
        .iter()
        .map(value)
        .collect::<Vec<_>>();
    dataset_checks::not_missing(&values)
        .diagnostic(text(input, "path").into(), text(input, "column").into())
        .into_iter()
        .collect()
}

/// The warning of a place where text order decided between two collected
/// date texts (CHECK-27).
fn text_date_order(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["path", "shorter", "longer"]);
    vec![yamaa_core::text_date_order::TextDateOrder {
        path: text(input, "path").into(),
        shorter: text(input, "shorter").into(),
        longer: text(input, "longer").into(),
    }
    .diagnostic()]
}

/// The warning of each selection over a row's base records that chose
/// nothing (LOOKUP-10).
fn unchosen_selection(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["selections", "counts"]);
    let selections = input
        .field("selections")
        .items()
        .iter()
        .map(|selection| {
            let selection = selection.closed(&["path", "identifier"]);
            yamaa_core::unchosen_selection::BaseSelection {
                path: text(selection, "path").into(),
                identifier: text(selection, "identifier").into(),
            }
        })
        .collect::<Vec<_>>();
    let counts = input
        .field("counts")
        .items()
        .iter()
        .map(|count| {
            let count = count.closed(&["spec_path", "count"]);
            yamaa_core::numeric_lifecycle::HandlerCount {
                spec_path: text(count, "spec_path").into(),
                handler: yamaa_core::numeric_lifecycle::HandlerKind::MultipleMatches,
                count: count.field("count").integer(),
            }
        })
        .collect::<Vec<_>>();
    yamaa_core::unchosen_selection::UnchosenSelection::of(&selections, &counts)
        .iter()
        .map(yamaa_core::unchosen_selection::UnchosenSelection::diagnostic)
        .collect()
}

fn column_diagnostic(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["check", "path", "column", "failures"]);
    dataset_checks::column_diagnostic(
        &check(input.field("check")),
        text(input, "path").into(),
        text(input, "column").into(),
        input.field("failures").integer(),
    )
    .into_iter()
    .collect()
}

/// A check that a scope may narrow has none, so it reads every row.
#[track_caller]
fn check(json: &Json) -> Check {
    if let Json::String(name) = json {
        return match name.as_str() {
            "mandatory" => Check::Mandatory(None),
            other => panic!("no column check {other:?}"),
        };
    }
    let [(kind, facts)] = json.members() else {
        panic!("a column check is one member: {json:?}")
    };
    match kind.as_str() {
        "allowed_values" => Check::AllowedValues(facts.items().iter().map(value).collect()),
        "range" => {
            let facts = facts.closed(&["min", "max"]);
            Check::Range {
                min: facts.get("min").map(value),
                max: facts.get("max").map(value),
            }
        }
        "max_length" => Check::MaxLength(facts.integer()),
        "data_type" => Check::DataType {
            form: *Form::ALL
                .iter()
                .find(|form| form.name() == facts.text())
                .unwrap_or_else(|| panic!("no data type form {facts:?}")),
            scope: None,
        },
        "numeric_width" => {
            let facts = facts.closed(&["length", "significant_digits"]);
            let bound = match (facts.get("length"), facts.get("significant_digits")) {
                (Some(max), None) => NumericWidth::Length(max.integer()),
                (None, Some(max)) => NumericWidth::SignificantDigits(max.integer()),
                _ => panic!("a numeric width declares one field: {facts:?}"),
            };
            Check::NumericWidth { bound, scope: None }
        }
        "matches" => {
            Check::Matches(Pattern::compile(facts.text()).expect("a pattern that compiles"))
        }
        "codelist" => {
            let facts = facts.closed(&["id", "values"]);
            Check::Codelist {
                id: text(facts, "id").into(),
                values: facts.field("values").items().iter().map(value).collect(),
            }
        }
        "value_entries" => Check::ValueEntries(
            facts
                .items()
                .iter()
                .map(|entry| {
                    let entry = entry.closed(&["id", "where"]);
                    (text(entry, "id").into(), clause(entry.field("where")))
                })
                .collect(),
        ),
        "value_entry_match" => {
            let facts = facts.closed(&["id", "where"]);
            Check::ValueEntryMatch {
                id: text(facts, "id").into(),
                clause: clause(facts.field("where")),
            }
        }
        other => panic!("no column check {other:?}"),
    }
}

#[track_caller]
fn clause(json: &Json) -> WhereClause {
    WhereClause {
        terms: json
            .items()
            .iter()
            .map(|term| {
                let term = term.closed(&["column", "values"]);
                WhereTerm::listed(
                    term.field("column").integer(),
                    term.field("values")
                        .items()
                        .iter()
                        .map(|listed| listed.text().into())
                        .collect(),
                )
            })
            .collect(),
    }
}

fn matches_pattern(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["pattern", "path"]);
    let pattern = text(input, "pattern");
    match Pattern::compile(pattern) {
        Ok(_) => Vec::new(),
        Err(CompileError::Invalid { .. }) => vec![dataset_checks::invalid_pattern_diagnostic(
            text(input, "path").into(),
            pattern.into(),
        )],
        Err(other) => panic!("a pattern refused with no language finding: {other:?}"),
    }
}

fn round_half_away_from_zero(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["source", "path", "digits", "value"]);
    let rounding = Rounding::new(
        text(input, "source"),
        text(input, "path"),
        text(input, "digits"),
    )
    .expect("admitted digits");
    let value = value(input.field("value"));
    rounding
        .apply(ValueRef::from(&value))
        .err()
        .into_iter()
        .collect()
}

fn incomparable_sources(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["sources", "types", "path"]);
    let sources = input
        .field("sources")
        .items()
        .iter()
        .map(|source| source.text().to_owned())
        .collect::<Vec<_>>();
    let types = input
        .field("types")
        .items()
        .iter()
        .map(column_type)
        .collect::<Vec<_>>();
    vec![scalar_language::incomparable_diagnostic(
        &sources,
        &types,
        text(input, "path"),
    )]
}

fn project_environment(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["language", "lock", "functions", "codelists", "findings"]);
    let draft = draft(input);
    project_environment_diagnostics::diagnostics(&draft, &findings(input, &draft))
        .expect("a complete projection")
}

#[track_caller]
pub(super) fn draft(input: &Json) -> Draft {
    Draft {
        language: match input.field("language") {
            Json::Null => None,
            host => Some(language(host.text())),
        },
        lock: match input.field("lock") {
            Json::Null => None,
            lock => {
                let lock = lock.closed(&["written", "kind"]);
                Some(LockReference {
                    written: text(lock, "written").into(),
                    kind: match text(lock, "kind") {
                        "uv" => LockKind::Uv,
                        "renv" => LockKind::Renv,
                        other => panic!("no lock kind {other:?}"),
                    },
                })
            }
        },
        functions: match input.field("functions") {
            Json::Null => None,
            files => Some(files.items().iter().map(function_file).collect()),
        },
        codelists: input
            .field("codelists")
            .items()
            .iter()
            .map(codelist_source)
            .collect(),
    }
}

#[track_caller]
pub(super) fn findings(input: &Json, draft: &Draft) -> Vec<project_environment::Finding> {
    let Some(stated) = input.get("findings") else {
        return project_environment::validate(draft);
    };
    stated
        .items()
        .iter()
        .map(|finding| project_environment::Finding::Function {
            function: finding.field("function").integer(),
            finding: function_finding(finding),
        })
        .collect()
}

#[track_caller]
fn function_finding(json: &Json) -> project_function::Finding {
    use project_function::Finding as F;
    let json = json.closed(&[
        "function",
        "finding",
        "language",
        "parameter",
        "case",
        "tag",
        "argument",
        "obligation",
    ]);
    let parameter = || json.field("parameter").integer();
    let case = || json.field("case").integer();
    let tag = || json.field("tag").integer();
    let argument = || json.field("argument").integer();
    match text(json, "finding") {
        "invalid_name" => F::InvalidName,
        "missing_implementation" => F::MissingImplementation,
        "invalid_implementation" => F::InvalidImplementation(language(text(json, "language"))),
        "empty_description" => F::EmptyDescription,
        "negative_comparison_decimals" => F::NegativeComparisonDecimals,
        "invalid_parameter_name" => F::InvalidParameterName {
            parameter: parameter(),
        },
        "duplicate_parameter" => F::DuplicateParameter {
            parameter: parameter(),
        },
        "required_default" => F::RequiredDefault {
            parameter: parameter(),
        },
        "missing_default" => F::MissingDefault {
            parameter: parameter(),
        },
        "invalid_default" => F::InvalidDefault {
            parameter: parameter(),
        },
        "invalid_case_id" => F::InvalidCaseId { case: case() },
        "duplicate_case_id" => F::DuplicateCaseId { case: case() },
        "empty_coverage" => F::EmptyCoverage { case: case() },
        "duplicate_coverage" => F::DuplicateCoverage {
            case: case(),
            tag: tag(),
        },
        "invalid_coverage" => F::InvalidCoverage {
            case: case(),
            tag: tag(),
        },
        "unsupported_evidence" => F::UnsupportedEvidence {
            case: case(),
            tag: tag(),
        },
        "duplicate_argument" => F::DuplicateArgument {
            case: case(),
            argument: argument(),
        },
        "unknown_argument" => F::UnknownArgument {
            case: case(),
            argument: argument(),
        },
        "missing_required_argument" => F::MissingRequiredArgument {
            case: case(),
            parameter: parameter(),
        },
        "argument_type" => F::ArgumentType {
            case: case(),
            argument: argument(),
        },
        "invalid_result" => F::InvalidResult { case: case() },
        "missing_obligation" => F::MissingObligation(text(json, "obligation").into()),
        other => panic!("no function definition finding {other:?}"),
    }
}

/// As `yaml/schema_function.yaml` says, `required` defaults to true,
/// `accepts_missing` and `may_return_missing` to false and
/// `comparison_decimals` to 4.
#[track_caller]
fn function_file(json: &Json) -> ast::Function {
    let implementations = json
        .field("implementations")
        .items()
        .iter()
        .map(|implementation| match implementation.items() {
            [host, callable] => (language(host.text()), callable.text()),
            other => panic!("an implementation is a [language, callable] pair: {other:?}"),
        })
        .collect::<Vec<_>>();
    if json.get("identity").is_some() {
        let json = json.closed(&["identity", "implementations"]);
        return definition(text(json, "identity")).file(&implementations);
    }
    let json = json.closed(&[
        "name",
        "description",
        "params",
        "returns",
        "may_return_missing",
        "comparison_decimals",
        "implementations",
        "tests",
    ]);
    let flag = |json: &Json, key: &str| json.get(key).is_some_and(Json::boolean);
    Definition {
        name: text(json, "name").into(),
        // The callables are the pairs `file` writes.
        function: String::new(),
        description: text(json, "description").into(),
        params: json
            .field("params")
            .items()
            .iter()
            .map(|parameter| {
                let parameter =
                    parameter.closed(&["name", "type", "required", "default", "accepts_missing"]);
                Parameter {
                    name: text(parameter, "name").into(),
                    kind: value_type(parameter.field("type")),
                    required: parameter.get("required").is_none_or(Json::boolean),
                    default: parameter.get("default").map(value),
                    accepts_missing: flag(parameter, "accepts_missing"),
                }
            })
            .collect(),
        returns: column_type(json.field("returns")),
        may_return_missing: flag(json, "may_return_missing"),
        comparison_decimals: json
            .get("comparison_decimals")
            .map_or(4, |decimals| decimals.integer()),
        tests: json
            .field("tests")
            .items()
            .iter()
            .map(|case| {
                let case = case.closed(&["id", "covers", "args", "result"]);
                Case {
                    id: text(case, "id").into(),
                    covers: case
                        .field("covers")
                        .items()
                        .iter()
                        .map(|tag| tag.text().into())
                        .collect(),
                    args: case
                        .field("args")
                        .members()
                        .iter()
                        .map(|(name, argument)| (name.clone(), value(argument)))
                        .collect(),
                    result: value(case.field("result")),
                }
            })
            .collect(),
    }
    .file(&implementations)
}

fn function_file_scalars(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["findings"]);
    let findings = input
        .field("findings")
        .items()
        .iter()
        .map(scalar_finding)
        .collect::<Vec<_>>();
    project_environment_diagnostics::function_file_scalar_diagnostics(&findings)
        .expect("a complete projection")
}

#[track_caller]
pub(super) fn scalar_finding(finding: &Json) -> Finding {
    let finding = finding.closed(&["path", "node", "kind", "value"]);
    Finding {
        path: text(finding, "path").into(),
        node: finding.field("node").integer(),
        kind: match text(finding, "kind") {
            "normalized_shape" => Kind::NormalizedShape,
            "integer_range" => Kind::IntegerRange,
            "invalid_date" => Kind::InvalidDate,
            "invalid_datetime" => Kind::InvalidDateTime,
            other => panic!("no function file value finding {other:?}"),
        },
        value: finding.get("value").map(|written| written.text().into()),
    }
}

fn invalid_packaging_lock(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["language", "project", "written"]);
    vec![project_environment_diagnostics::invalid_packaging_lock(
        language(text(input, "language")),
        text(input, "project"),
        text(input, "written"),
    )]
}
