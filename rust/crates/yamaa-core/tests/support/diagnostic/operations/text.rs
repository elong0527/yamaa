//! The text verbs' entry points (TEXT-1 to TEXT-10, TEXT-13 to TEXT-16).
use super::{text, value, File};
use crate::support::diagnostic::json::Json;
use yamaa_core::{
    diagnostic::Diagnostic,
    table::ValueRef,
    text_case::{Case, StringCase},
    text_decimal::{Admission, StringDecimal},
    text_extract::{Error as ExtractError, Step, StringExtract},
    text_missing::{self, MissingCountedText},
    text_pad::StringPad,
    text_position::{DeclarationError, Fields, StringLength, StringSubstr},
    text_template::StringTemplate,
};

pub(super) const FILES: &[File] = &[fixture!("text.json")];

pub(super) fn run(operation: &str, input: &Json) -> Option<Vec<Diagnostic>> {
    Some(match operation {
        "str_case" => str_case(input),
        "str_decimal" => str_decimal(input),
        "str_decimal_apply" => str_decimal_apply(input),
        "str_extract" => str_extract(input),
        "str_extract_apply" => str_extract_apply(input),
        "str_extract_unknown" => str_extract_unknown(input),
        "str_extract_unmatched" => str_extract_unmatched(input),
        "str_length" => str_length(input),
        "str_pad" => str_pad(input),
        "str_substr" => str_substr(input),
        "str_substr_apply" => str_substr_apply(input),
        "str_template" => str_template(input),
        "str_template_missing" => str_template_missing(input),
        _ => return None,
    })
}

const SUBSTR: [&str; 5] = ["source", "path", "start", "length", "piece"];

fn str_substr(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&SUBSTR);
    match substr(input) {
        Ok(_) => Vec::new(),
        Err(refusal) => refusal
            .diagnostic(text(input, "path"))
            .into_iter()
            .collect(),
    }
}

fn str_substr_apply(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&[SUBSTR.as_slice(), &["value"]].concat());
    let value = value(input.field("value"));
    applied(
        input,
        substr(input)
            .expect("an admitted declaration")
            .apply(ValueRef::from(&value)),
    )
}

fn applied(input: &Json, step: Result<text_missing::Step, text_missing::Error>) -> Vec<Diagnostic> {
    match step {
        Ok(_) => Vec::new(),
        Err(text_missing::Error::Diagnostic(diagnostic)) => vec![diagnostic],
        Err(text_missing::Error::Limit(limit)) => {
            panic!("{input:?} writes text within the limit, not {limit}")
        }
    }
}

fn substr(input: &Json) -> Result<StringSubstr, DeclarationError> {
    StringSubstr::new(
        text(input, "source").into(),
        text(input, "path").into(),
        Fields {
            start: input.get("start").map(Json::text),
            length: input.get("length").map(Json::text),
            piece: input.get("piece").map(Json::text),
        },
        None,
    )
}

fn str_length(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["source", "path", "value"]);
    let operation = StringLength::new(
        text(input, "source").into(),
        text(input, "path").into(),
        None,
    )
    .expect("an admitted declaration");
    let value = value(input.field("value"));
    applied(input, operation.apply(ValueRef::from(&value)))
}

fn str_pad(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["source", "path", "width"]);
    let path = text(input, "path");
    match StringPad::new(text(input, "source"), path, text(input, "width")) {
        Ok(_) => Vec::new(),
        Err(refusal) => refusal.diagnostic(path).into_iter().collect(),
    }
}

const DECIMAL: [&str; 4] = ["source", "path", "decimals", "width"];

fn str_decimal(input: &Json) -> Vec<Diagnostic> {
    match decimal(input.closed(&DECIMAL)) {
        Ok(_) => Vec::new(),
        Err(Admission::Findings(findings)) => findings,
        Err(Admission::Shape) => panic!("the lowering never writes {input:?}"),
    }
}

fn str_decimal_apply(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&[DECIMAL.as_slice(), &["value"]].concat());
    let value = value(input.field("value"));
    let operation = decimal(input).expect("an admitted declaration");
    applied(input, operation.apply(ValueRef::from(&value)))
}

fn decimal(input: &Json) -> Result<StringDecimal, Admission> {
    StringDecimal::new(
        text(input, "source").into(),
        text(input, "path").into(),
        text(input, "decimals"),
        input.get("width").map(Json::text),
        None,
    )
}

fn str_case(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["source", "path", "case", "value"]);
    let case = match text(input, "case") {
        "upper" => Case::Upper,
        "lower" => Case::Lower,
        "sentence" => Case::Sentence,
        "title" => Case::Title,
        other => panic!("no case {other:?}"),
    };
    let operation = StringCase::new(
        text(input, "source").into(),
        text(input, "path").into(),
        case,
        None,
    )
    .expect("an admitted declaration");
    let value = value(input.field("value"));
    applied(input, operation.apply(ValueRef::from(&value)))
}

fn str_template(input: &Json) -> Vec<Diagnostic> {
    template(input.closed(&["template", "path"]))
        .declaration_diagnostic()
        .cloned()
        .into_iter()
        .collect()
}

fn str_template_missing(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&["template", "path", "part"]);
    template(input)
        .missing_diagnostic(input.field("part").integer())
        .into_iter()
        .collect()
}

fn template(input: &Json) -> StringTemplate {
    StringTemplate::new(
        text(input, "template").into(),
        text(input, "path").into(),
        None,
    )
    .expect("an admitted declaration")
}

const EXTRACT: [&str; 4] = ["source", "path", "pattern", "group"];

fn str_extract(input: &Json) -> Vec<Diagnostic> {
    extract(input.closed(&EXTRACT))
        .declaration_diagnostic()
        .cloned()
        .into_iter()
        .collect()
}

fn str_extract_apply(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&[EXTRACT.as_slice(), &["value"]].concat());
    let value = value(input.field("value"));
    match extract(input).apply(ValueRef::from(&value)) {
        Ok(_) => Vec::new(),
        Err(ExtractError::Diagnostic(diagnostic)) => vec![diagnostic],
    }
}

fn str_extract_unmatched(input: &Json) -> Vec<Diagnostic> {
    let input = input.closed(&[EXTRACT.as_slice(), &["value"]].concat());
    extract(input)
        .failure_diagnostic(Step::NoMatch(text(input, "value")))
        .into_iter()
        .collect()
}

fn str_extract_unknown(input: &Json) -> Vec<Diagnostic> {
    vec![extract(input.closed(&EXTRACT)).unknown_diagnostic()]
}

fn extract(input: &Json) -> StringExtract {
    StringExtract::new(
        text(input, "source").into(),
        text(input, "path").into(),
        text(input, "pattern").into(),
        text(input, "group").into(),
        None,
        None,
    )
    .expect("an admitted declaration")
}
