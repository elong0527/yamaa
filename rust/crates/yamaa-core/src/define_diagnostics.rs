use crate::json::Value as JsonValue;
use crate::{
    diagnostic::ConditionCode,
    submission_composition::{Dataset, Finding},
};

/// A trailing `Z`, the ISO 8601 UTC designator, may mark the text as UTC; the
/// text is held as written, designator included (DEFINE-3).
pub fn created_text(written: &str) -> Result<&str, Finding> {
    let civil = written.strip_suffix('Z').unwrap_or(written);
    if civil.len() == 19 && civil.parse::<crate::temporal::DateTime>().is_ok() {
        Ok(written)
    } else {
        Err(creation_refusal(
            "expected whole-second civil datetime",
            JsonValue::String(written.into()),
        ))
    }
}
pub fn creation_refusal(detail: &str, value: JsonValue) -> Finding {
    Finding::cause(ConditionCode::DefineCreatedInvalid, "created", detail).with("value", value)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetRelation {
    Independent,
    ArtifactCollision,
    TransportCollision,
}
/// `target` is the colliding file as written, which the finding names as its
/// `path` (JSON-2).
pub fn admit_relation(
    relation: TargetRelation,
    path: &str,
    target: &str,
    detail: &str,
) -> Result<(), Finding> {
    let code = match relation {
        TargetRelation::Independent => return Ok(()),
        TargetRelation::ArtifactCollision => ConditionCode::DefineArtifactCollision,
        TargetRelation::TransportCollision => ConditionCode::DefineTransportCollision,
    };
    Err(Finding::cause(code, path, detail).with("path", target))
}
/// DEFINE-16: the listing at `path` publishes the artifact of `dataset`
/// outside the directory of the document the project writes as `define`, so
/// no leaf can name it without a parent traversal.
pub fn artifact_outside_document(
    path: &str,
    dataset: &str,
    artifact: &str,
    define: &str,
) -> Finding {
    let mut finding = Finding::cause(
        ConditionCode::DefineArtifactOutsidePackage,
        path,
        "artifact must be inside the Define package",
    );
    for (key, text) in [
        ("dataset", dataset),
        ("artifact", artifact),
        ("define", define),
    ] {
        finding
            .context
            .insert(key.into(), JsonValue::String(text.into()));
    }
    finding
}
/// DEFINE-24: generated text at `path` holds a carriage return or a tab, or an
/// attribute value holds a line feed.
pub fn xml_whitespace(path: &str, character: char) -> Finding {
    let whitespace = match character {
        '\r' => "carriage_return",
        '\t' => "tab",
        _ => "line_feed",
    };
    Finding::cause(
        ConditionCode::SubmissionXmlWhitespace,
        path,
        "forbidden XML whitespace",
    )
    .with("whitespace", whitespace)
}
/// DEFINE-25: the generated document at `path` would break the selected
/// Define-XML schema `facet` names.
pub fn xml_invalid(path: &str, facet: &str, value: JsonValue) -> Finding {
    Finding::cause(
        ConditionCode::SubmissionXmlInvalid,
        path,
        &format!("schema_violation: {facet}"),
    )
    .with("value", value)
}
pub fn xpt_file_too_large(dataset: &Dataset, bytes: u64) -> Finding {
    let mut finding = transport_file_finding(
        ConditionCode::XptFileTooLarge,
        dataset,
        "transport file larger than 5000000000 bytes",
    );
    finding
        .context
        .insert("bytes".into(), JsonValue::from(bytes));
    finding
}
/// XPT-10: the last row of `dataset`, `row`, encodes to blanks only, which a
/// reader cannot tell from the final record's padding.
pub fn xpt_last_row_blank(dataset: &Dataset, row: usize) -> Finding {
    let mut finding = transport_file_finding(
        ConditionCode::XptLastRowBlank,
        dataset,
        "the last row encodes to blanks only",
    );
    finding.context.insert("row".into(), JsonValue::from(row));
    finding
}
fn transport_file_finding(code: ConditionCode, dataset: &Dataset, detail: &str) -> Finding {
    let mut finding = Finding::cause(code, &format!("datasets.{}.artifact", dataset.id()), detail);
    for (key, text) in [("dataset", dataset.id()), ("artifact", dataset.artifact())] {
        finding
            .context
            .insert(key.into(), JsonValue::String(text.into()));
    }
    finding
}
