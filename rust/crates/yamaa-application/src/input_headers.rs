//! The static check with the inputs' headers read: the names and
//! types of the fields each input's file stores, and none of its records.
use crate::{
    decoder::Decoder,
    file_preparation::FileSpecification,
    file_resources::{Error, HeldPort},
    source_decoding::{header_schema, Error as DecodeError},
    specification_diagnostics,
};
use yamaa_core::{
    application_issue::{Fault, Step},
    decoder::Decoder as _,
    diagnostic::Diagnostic,
    limits::Limits,
    resolver::{Failure, Name, Resolver},
    specification::{Checked, SourceDeclaration},
    specification_run::RunError,
    table::{TableAccess, TableSchema},
};

/// Read the header of each input whose stored fields the specification does
/// not decide, as a run reads the input, then bind over what they store. An
/// input that cannot be read is an issue ahead of the binding's, and its
/// fields stay unverified, so one missing file hides nothing of the others.
pub(crate) fn check(prepared: &FileSpecification) -> Checked {
    let specification = prepared.run().compiled();
    let sources = specification.sources();
    let mut scope = prepared.run_scope(None);
    let mut port = HeldPort::new(&mut scope, &[]);
    let mut stored: Vec<Option<TableSchema>> = vec![None; sources.len()];
    let mut issues = Vec::new();
    for &index in specification.open_inputs() {
        match read(prepared, &mut port, index) {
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

fn read(
    prepared: &FileSpecification,
    port: &mut HeldPort<'_>,
    index: usize,
) -> Result<TableSchema, Vec<Diagnostic>> {
    let specification = prepared.run().compiled();
    let source = &specification.sources()[index];
    let name = Name::Input(source);
    let captured = port
        .inspect(name)
        .and_then(|_| port.capture(name))
        .map_err(|error| unreadable(prepared, port, source, &error))?;
    Limits::source_bytes(captured.bytes.len()).map_err(|error| {
        let bound = RunError::<DecodeError>::Boundary {
            source: index,
            error,
        };
        crate::resource_diagnostics::run_limit(&bound, specification.sources())
            .map(|refusal| refusal.diagnostic(Step::Ingest, Fault::SourceLimit))
            .into_iter()
            .collect::<Vec<_>>()
    })?;
    let interpretation = specification
        .source_interpretation(index)
        .expect("admitted source interpretation");
    // A resolver may serve an input as a table it holds rather than bytes.
    let held = captured.table.as_ref().and_then(|table| {
        Decoder::<std::convert::Infallible>::default().served_table(
            source,
            table.as_ref(),
            interpretation,
            None,
        )
    });
    match held {
        Some(table) => table.map(|table| table.schema().clone()),
        None => header_schema(source, &captured.bytes, interpretation),
    }
    .map_err(|error| refused(&error, source))
}

/// What a run reports of an input its resolver cannot give.
fn unreadable(
    prepared: &FileSpecification,
    port: &HeldPort<'_>,
    source: &SourceDeclaration,
    error: &Error,
) -> Vec<Diagnostic> {
    let written = prepared
        .run()
        .document()
        .written_source_path(&source.name)
        .unwrap_or(&source.path);
    match port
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
