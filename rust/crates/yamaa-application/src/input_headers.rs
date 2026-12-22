//! The static check with the inputs' headers read: the names and
//! types of the fields each input's file stores, and none of its records.
use crate::{
    file_preparation::FileSpecification,
    file_resources::{Error, Resources},
    source_decoding::{header_end, header_schema, served_schema, Error as DecodeError},
    specification_diagnostics,
};
use yamaa_core::{
    application_issue::Step,
    diagnostic::Diagnostic,
    resolver::{Failure, Name, Resolver},
    specification::{Checked, SourceDeclaration},
    table::TableSchema,
};

/// Read the header of each input whose stored fields the specification does
/// not decide, as a run reads the input, then bind over what they store. An
/// input that cannot be read is an issue ahead of the binding's, and its
/// fields stay unverified, so one missing file hides nothing of the others.
pub(crate) fn check(prepared: &FileSpecification) -> Checked {
    let specification = prepared.run().compiled();
    let sources = specification.sources();
    let mut stored: Vec<Option<TableSchema>> = vec![None; sources.len()];
    let mut issues = Vec::new();
    for &index in specification.open_inputs() {
        match read(prepared, index) {
            Ok(schema) => stored[index] = Some(schema),
            Err(found) => issues.extend(found),
        }
    }
    let stored = stored.iter().map(Option::as_ref).collect::<Vec<_>>();
    match specification.check(&stored) {
        Ok(checked) => {
            issues.extend(checked.diagnostics);
            Checked {
                diagnostics: issues,
                unverified: checked.unverified,
            }
        }
        Err(error) => {
            issues.extend(refused(&DecodeError::Bind(error), specification.source()));
            Checked {
                diagnostics: issues,
                unverified: Vec::new(),
            }
        }
    }
}

/// What the input's header names and types. A local file is read no further
/// than its header needs; a file whose format is checked as a whole, or that
/// a resolver serves, is held whole. Either is let go before the next input
/// is read, so a check never holds two.
fn read(prepared: &FileSpecification, index: usize) -> Result<TableSchema, Vec<Diagnostic>> {
    let specification = prepared.run().compiled();
    let source = &specification.sources()[index];
    let interpretation = specification
        .source_interpretation(index)
        .expect("admitted source interpretation");
    let mut scope = prepared.run_scope(None);
    let resources = scope.resources_mut();
    let start = resources.input_start(&source.path, |bytes| {
        header_end(source, bytes, interpretation) < bytes.len()
    });
    let schema = match start {
        Some(start) => start.map(|bytes| header_schema(source, &bytes, interpretation)),
        None => {
            let name = Name::Input(source);
            let captured = resources
                .inspect(name)
                .and_then(|_| Resolver::capture(resources, name));
            // A resolver may serve an input as a table it holds, not bytes.
            captured.map(|captured| {
                let table = captured.table.as_ref();
                table
                    .and_then(|table| served_schema(source, table.as_ref(), interpretation))
                    .unwrap_or_else(|| header_schema(source, &captured.bytes, interpretation))
            })
        }
    };
    schema
        .map_err(|error| unreadable(prepared, resources, source, &error))?
        .map_err(|error| refused(&error, source))
}

/// What a run reports of an input its resolver cannot give.
fn unreadable(
    prepared: &FileSpecification,
    resources: &Resources,
    source: &SourceDeclaration,
    error: &Error,
) -> Vec<Diagnostic> {
    let written = prepared
        .run()
        .document()
        .written_source_path(&source.name)
        .unwrap_or(&source.path);
    match resources
        .failure(Name::Input(source), error)
        .and_then(Failure::resource)
    {
        Some(failure) => vec![failure.diagnostic(&source.name, written)],
        None => crate::file_application::resource_failure(Step::Capture, error),
    }
}

fn refused(error: &DecodeError, source: &SourceDeclaration) -> Vec<Diagnostic> {
    specification_diagnostics::failure(error, Some(source)).into_issues()
}
