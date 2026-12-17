//! The layers a linted specification composes on, admitted as composition
//! admits them (LAYER-1 to LAYER-4). Why a layer cannot be read does not
//! matter here: the chain is then not read at all, and validation reports
//! why.

use std::path::Path;

use yamaa_core::file_preparation::AliasCache;
use yamaa_core::inheritance::{self as graph, VersionedChain};
use yamaa_core::language::{FileType, LANGUAGE_VERSION};
use yamaa_core::resolver::{Name, Resolver};
use yamaa_core::schema::{Document as Values, SchemaStructure};

use crate::file_resources::Resources;

/// Also reads what a chain's layers name, such as the producer a copy entry
/// copies from (SPEC-9).
pub(super) type Port<'a> = AliasCache<'a, Resources>;

pub(super) fn read<T>(
    file: &Path,
    entry: Values,
    then: impl FnOnce(&SchemaStructure, &VersionedChain, &mut Port<'_>) -> Option<T>,
) -> Option<T> {
    let (mut resources, name) = crate::file_configuration::resources(file.to_str()?).ok()?;
    let source = Resolver::inspect(
        &mut resources,
        Name::Entry {
            declaring: None,
            written: &name,
        },
    )
    .ok()?;
    let captured = crate::shipped_schema::capture_versioned(FileType::Spec).ok()?;
    let schema = captured.structure();
    let mut port = AliasCache::new(&mut resources);
    let chain = graph::traverse_versioned(
        schema,
        LANGUAGE_VERSION,
        source,
        entry,
        None,
        &mut port,
        &mut crate::decoder::Decoder::<std::convert::Infallible>::default(),
    )
    .ok()?
    .chain;
    then(schema, &chain, &mut port)
}

/// The layer numbered `layer` in contribution order, spelled from the
/// entry's directory as the resolver respells a path (LAYER-10).
pub(super) fn spelled(chain: &VersionedChain, layer: usize, port: &mut Port<'_>) -> Option<String> {
    let entry = &chain.layers.last()?.source;
    let source = &chain.layers.get(layer)?.source;
    let name = source.identity.rsplit('/').next().unwrap_or_default();
    Some(
        port.rebase(source, entry, name)
            .unwrap_or_else(|_| source.display_path.clone()),
    )
}
