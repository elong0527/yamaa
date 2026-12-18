//! The yamaa file lint: departures from the written form the style guide
//! (`docs/articles/style.md`) fixes, and the fixes proved safe.
//!
//! A lint finding names how a file is written, never what it means: it has no
//! phase and no condition, and a file runs as its canonical form does.
//!
//! With `fix`, a file is rewritten only when the edited text reads as exactly
//! the values of the original, or for a canonical rewrite as exactly those
//! values with that rewrite applied, with the same comment lines, and does not
//! change when it is fixed again; a fixed 1.x file gives no validation finding
//! the original did not. Every file is read and admitted before any is
//! written, so a file that cannot be read or admitted refuses the whole call
//! and writes nothing.

#[cfg(feature = "yaml")]
mod authoring;
#[cfg(feature = "yaml")]
mod canonical;
#[cfg(feature = "yaml")]
mod checks;
#[cfg(feature = "yaml")]
mod document;
#[cfg(feature = "yaml")]
mod fields;
#[cfg(feature = "yaml")]
mod files;
#[cfg(feature = "yaml")]
mod fix;
#[cfg(feature = "yaml")]
mod functions;
#[cfg(feature = "yaml")]
mod inheritance;
#[cfg(feature = "yaml")]
mod layers;
#[cfg(feature = "yaml")]
mod restated;
#[cfg(feature = "yaml")]
mod unused;
#[cfg(feature = "yaml")]
mod window_keys;
#[cfg(feature = "yaml")]
mod window_tie;

#[cfg(all(test, feature = "yaml"))]
mod tests;

use crate::yaml_decode::DecodeFailure;
use yamaa_core::application_issue::{Fault, Step};
use yamaa_core::diagnostic::Diagnostic;

/// Every finding the lint reports, in the order the style guide names them.
pub const FINDINGS: [&str; 21] = [
    "field_order",
    "root_spacing",
    "entry_spacing",
    "blank_lines",
    "line_width",
    "invalid_suppression",
    "repeated_row_derivation",
    "redundant_intermediate",
    "missing_label",
    "redundant_long_form",
    "restated_default",
    "scalar_as_text",
    "number_for_text",
    "unused_input_key",
    "equality_filter",
    "empty_text_comparison",
    "window_tie",
    "partial_restatement",
    "restated_inherited_value",
    "unused_declaration",
    "uncalled_function",
];

/// One departure, at the one-based line and column where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub line: usize,
    pub column: usize,
    pub finding: &'static str,
    /// The spec path of the departure, `$` for the root.
    pub spec_path: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linted {
    /// The file's absolute path with forward slashes.
    pub file: String,
    pub findings: Vec<Finding>,
    pub fixed: bool,
}

#[derive(Debug)]
pub enum Error {
    Unavailable,
    Read {
        file: String,
        error: crate::file_resources::Error,
    },
    Source {
        file: String,
        failure: DecodeFailure,
    },
    /// The file declares `schema_version`: it is written in language version
    /// 0.5, which the engine does not read (SCHEMA-2).
    Language {
        file: String,
    },
    Write {
        file: String,
        error: crate::file_publication::Error,
    },
}

impl Error {
    pub fn file(&self) -> Option<&str> {
        match self {
            Self::Unavailable => None,
            Self::Read { file, .. }
            | Self::Source { file, .. }
            | Self::Language { file }
            | Self::Write { file, .. } => Some(file),
        }
    }

    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        use yamaa_core::application_issue::{rejected, resource_rejected};
        match self {
            Self::Unavailable => vec![rejected(Step::Prepare, Fault::YamlReaderUnavailable)],
            Self::Read { file, error } => {
                vec![crate::file_resources::caller_read_failure(file, error)]
            }
            Self::Source { file, failure } => source_diagnostics(file, failure),
            Self::Language { .. } => vec![yamaa_core::language::legacy_refusal(
                yamaa_core::language::LANGUAGE_VERSION,
            )],
            Self::Write { error, .. } => {
                if let crate::file_publication::Error::Limit(limit) = error {
                    return vec![resource_rejected(
                        Step::Output,
                        Fault::PublicationLimit,
                        limit.resource,
                        limit.limit,
                        limit.actual,
                        Vec::new(),
                    )];
                }
                vec![rejected(Step::Output, write_code(error))]
            }
        }
    }
}

fn source_diagnostics(file: &str, failure: &DecodeFailure) -> Vec<Diagnostic> {
    use yamaa_core::application_issue::{rejected, resource_rejected};
    use yamaa_core::diagnostic::ConditionCode;
    use yamaa_core::json::Value;
    let finding = |code, spec_path: String, context: Vec<(&str, Value)>| {
        Diagnostic::new(
            code,
            vec![spec_path],
            context
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    };
    match failure {
        DecodeFailure::NonAscii(..) | DecodeFailure::InvalidUtf8(_) => {
            crate::yaml_diagnostics::capture_diagnostics(failure, file).unwrap_or_default()
        }
        DecodeFailure::InvalidYaml { position, reason } => vec![finding(
            ConditionCode::SourceInvalidYaml,
            "$".into(),
            vec![
                ("line", Value::from(position.line)),
                ("column", Value::from(position.column)),
                ("reason", Value::String(reason.clone())),
            ],
        )],
        DecodeFailure::InvalidText(issues) => issues
            .iter()
            .map(|issue| {
                finding(
                    ConditionCode::SourceInvalidText,
                    issue.path.clone(),
                    vec![
                        (
                            "code_point",
                            Value::String(format!("U+{:04X}", issue.code_point)),
                        ),
                        ("offset", Value::from(issue.offset)),
                        ("path", Value::String(file.into())),
                    ],
                )
            })
            .collect(),
        DecodeFailure::Limit(limit) => vec![resource_rejected(
            Step::Prepare,
            Fault::ResourceLimit,
            limit.resource,
            limit.limit,
            limit.actual,
            Vec::new(),
        )],
        DecodeFailure::Unavailable => vec![rejected(Step::Prepare, Fault::YamlReaderUnavailable)],
        DecodeFailure::Internal => vec![rejected(Step::Prepare, Fault::YamlAdmission)],
    }
}

fn write_code(error: &crate::file_publication::Error) -> Fault {
    use crate::file_publication::Error as E;
    match error {
        E::Host(_) => Fault::HostPublicationFailure,
        E::InvalidTarget | E::Unreachable(_) => Fault::InvalidTarget,
        E::PathMismatch => Fault::PathMismatch,
        E::Limit(_) => Fault::PublicationLimit,
        E::StagingCollision => Fault::StagingCollision,
        E::Changed => Fault::TargetChanged,
        E::Io(_) => Fault::OutputPublicationFailed,
        E::Cleanup { .. } => Fault::CleanupIncomplete,
    }
}

/// A directory names the yamaa files beneath it in sorted path order, leaving
/// out hidden directories and any `.yaml` file whose root does not declare the
/// 1.x header with a `type` naming a file type.
pub fn lint(paths: &[String], fix: bool) -> Result<Vec<Linted>, Error> {
    #[cfg(feature = "yaml")]
    {
        files::lint(paths, fix)
    }
    #[cfg(not(feature = "yaml"))]
    {
        let _ = (paths, fix);
        Err(Error::Unavailable)
    }
}

/// Text has no location to read a `parent`, a fragment or a producer from, so
/// it gives no `partial_restatement`, no `restated_inherited_value` and no
/// `unused_declaration`.
pub fn check_text(text: &[u8]) -> Result<Vec<Finding>, DecodeFailure> {
    #[cfg(feature = "yaml")]
    {
        files::findings(text, None, false)
    }
    #[cfg(not(feature = "yaml"))]
    {
        let _ = text;
        Err(DecodeFailure::Unavailable)
    }
}

pub fn fix_text(text: &[u8]) -> Result<Vec<u8>, DecodeFailure> {
    #[cfg(feature = "yaml")]
    {
        let document = document::Document::parse(text)?;
        Ok(fix::fix_text(&document.text, false).into_bytes())
    }
    #[cfg(not(feature = "yaml"))]
    {
        let _ = text;
        Err(DecodeFailure::Unavailable)
    }
}
