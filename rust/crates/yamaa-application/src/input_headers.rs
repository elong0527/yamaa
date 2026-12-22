//! The static check with the inputs' headers read: the names and
//! types of the fields each input's file stores, and none of its records.
use crate::{
    file_preparation::FileSpecification,
    file_resources::{Error, Resources},
    host_resources::InputFile,
    source_decoding::{header_end, header_schema, served_schema, Error as DecodeError},
    specification_diagnostics,
};
use std::{any::Any, sync::Arc};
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
    let mut read = Vec::new();
    for inputs in files(prepared) {
        read.extend(inputs.iter().copied().zip(schemas(prepared, &inputs)));
    }
    read.sort_by_key(|&(index, _)| index);
    let mut stored: Vec<Option<TableSchema>> = vec![None; sources.len()];
    let mut issues = Vec::new();
    for (index, schema) in read {
        match schema {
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

/// The inputs whose headers are read, those that reach one file together:
/// they observe one reading of it (FILE-9). An input whose name reaches no
/// file stands alone, and its reading reports why.
fn files(prepared: &FileSpecification) -> Vec<Vec<usize>> {
    let specification = prepared.run().compiled();
    let mut scope = prepared.run_scope(None);
    let resources = scope.resources_mut();
    let mut files: Vec<(Option<InputFile>, Vec<usize>)> = Vec::new();
    for &index in specification.open_inputs() {
        let file = resources
            .input_file(&specification.sources()[index].path)
            .ok();
        let known = files.iter_mut().find(|(known, _)| {
            let both = known.as_ref().zip(file.as_ref());
            both.is_some_and(|(known, file)| known.is(file))
        });
        match known {
            Some((_, inputs)) => inputs.push(index),
            None => files.push((file, vec![index])),
        }
    }
    files.into_iter().map(|(_, inputs)| inputs).collect()
}

/// What the header of the one file `inputs` reach names and types, for each of
/// them. A local file is read no further than its header needs; a file whose
/// format is checked as a whole, or that a resolver serves, is held whole.
/// Either is let go before the next file is read, so a check never holds two.
fn schemas(
    prepared: &FileSpecification,
    inputs: &[usize],
) -> Vec<Result<TableSchema, Vec<Diagnostic>>> {
    let specification = prepared.run().compiled();
    let inputs = inputs
        .iter()
        .map(|&index| {
            let interpretation = specification
                .source_interpretation(index)
                .expect("admitted source interpretation");
            (&specification.sources()[index], interpretation)
        })
        .collect::<Vec<_>>();
    // A resolver may serve an input as a table it holds, not bytes.
    let decoded = |bytes: &[u8], table: Option<&Arc<dyn Any + Send + Sync>>| {
        let schema = |&(source, interpretation): &(&SourceDeclaration, _)| {
            table
                .and_then(|table| served_schema(source, table.as_ref(), interpretation))
                .unwrap_or_else(|| header_schema(source, bytes, interpretation))
                .map_err(|error| refused(&error, source))
        };
        inputs.iter().map(schema).collect::<Vec<_>>()
    };
    let mut scope = prepared.run_scope(None);
    let resources = scope.resources_mut();
    let (first, _) = inputs[0];
    let start = resources.input_start(&first.path, |bytes| {
        let past = |&(source, interpretation): &(&SourceDeclaration, _)| {
            header_end(source, bytes, interpretation) < bytes.len()
        };
        inputs.iter().all(past)
    });
    let read = match start {
        Some(start) => start.map(|bytes| decoded(&bytes, None)),
        None => {
            let name = Name::Input(first);
            let captured = resources
                .inspect(name)
                .and_then(|_| Resolver::capture(resources, name));
            captured.map(|captured| decoded(&captured.bytes, captured.table.as_ref()))
        }
    };
    read.unwrap_or_else(|error| {
        let refusal = |&(source, _): &(&SourceDeclaration, _)| {
            Err(unreadable(prepared, resources, source, &error))
        };
        inputs.iter().map(refusal).collect()
    })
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
