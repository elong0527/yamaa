use crate::inheritance::{Source, VersionedChain};
use crate::resolution::{self, Order};
use crate::resolver::Resolver;
use crate::schema::{
    shorthand_key, written_path, CompositionOrigin, Document, DocumentError, DocumentNode as N,
    LayerNodeOrigin, LayerProvenance, NormalizationError, NormalizedDocument, SchemaDiagnostic,
    SchemaOrigin, SchemaSource, SchemaStructure, SpecPath, VersionedCompositionError,
};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct FailureContext<E> {
    pub error: E,
    pub input: Option<Document>,
    pub provenance: Vec<LayerProvenance>,
    pub sources: Vec<String>,
}

/// The layer at `source`, its relative paths respelled from the entry
/// (LAYER-10). Node indices are kept, so origins addressing the layer still
/// hold.
fn rebased<R: Resolver>(
    document: &Document,
    source: &Source,
    entry: &Source,
    bases: &Bases,
    resolver: &mut R,
) -> Result<Document, Rebase<R::Error>> {
    let mut paths = Vec::new();
    if let Some(input) = document.field(document.root(), "input") {
        if let N::Mapping(inputs) = &document.nodes()[input] {
            for &(name, declaration) in inputs {
                let from_entry = matches!(&document.nodes()[name], N::Text(name) if bases.inputs.get(name) == Some(&true));
                for field in ["path", "schema"] {
                    if let Some(id) = document.field(declaration, field) {
                        paths.push((id, from_entry));
                    }
                }
            }
        }
    }
    if let Some(output) = document.field(document.root(), "output") {
        for field in ["path", "report"] {
            if let Some(id) = document.field(output, field) {
                paths.push((id, bases.output));
            }
        }
    }
    let mut nodes = document.nodes().to_vec();
    for (id, from_entry) in paths {
        if let N::Text(written) = &document.nodes()[id] {
            let path = resolver
                .rebase(if from_entry { entry } else { source }, entry, written)
                .map_err(Rebase::Path)?;
            nodes[id] = N::Text(path);
        }
    }
    Document::new(nodes, document.root()).map_err(Rebase::Document)
}

enum Rebase<E> {
    Path(E),
    Document(DocumentError),
}

/// Whether each declaration's composed `relative_to` selects the entry's
/// directory (FILE-2). A declaration that no layer gives one selects the
/// declaring layer.
#[derive(Default)]
struct Bases {
    inputs: BTreeMap<String, bool>,
    output: bool,
}

fn record_bases(document: &Document, bases: &mut Bases) {
    let entry = |base: usize| matches!(&document.nodes()[base], N::Text(base) if base == "entry");
    if let Some(N::Mapping(inputs)) = document
        .field(document.root(), "input")
        .map(|input| &document.nodes()[input])
    {
        for &(name, source) in inputs {
            let N::Text(name) = &document.nodes()[name] else {
                continue;
            };
            if let Some(base) = document.field(source, "relative_to") {
                bases.inputs.insert(name.clone(), entry(base));
            }
        }
    }
    if let Some(base) = document
        .field(document.root(), "output")
        .and_then(|output| document.field(output, "relative_to"))
    {
        bases.output = entry(base);
    }
}

/// The resolved specification of a 1.x chain: its layers composed root
/// ancestor first and normalized at the version the chain needs (LAYER-1,
/// P-VER-1). It holds no `parent` and no `clear`, uses the long form of every
/// shorthand and expands every named window (LAYER-14).
#[derive(Debug)]
pub struct ResolvedVersioned {
    pub document: Document,
    /// Parallel to `document`'s nodes: each node's occurrence in the layer
    /// that wrote it, as written, or the schema default it came from.
    pub origins: Vec<LayerNodeOrigin>,
    /// The layer, numbered in contribution order, that contributed each
    /// written path, keyed members named by identity (P-CLR-2).
    pub provenance: Vec<LayerProvenance>,
    pub pruned: Vec<PrunedVersioned>,
}

/// A declaration pruning removed from a composed 1.x chain (LAYER-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrunedVersioned {
    pub declaration: resolution::Declaration,
    pub readers: Vec<resolution::Declaration>,
    /// The declaration's spec path with the occurrence that declares it,
    /// then each value inside it that a layer other than the one writing the
    /// value holding it wrote, at its spec path, in the composition's order.
    pub writes: Vec<(String, LayerNodeOrigin)>,
}

fn writes(
    document: &Document,
    node: usize,
    declaration: &resolution::Declaration,
    origins: &[LayerNodeOrigin],
    shorthand: &[bool],
) -> Vec<(String, LayerNodeOrigin)> {
    fn within(
        document: &Document,
        node: usize,
        path: &str,
        layer: Option<usize>,
        known: (&[LayerNodeOrigin], &[bool], Option<&str>),
        out: &mut Vec<(String, LayerNodeOrigin)>,
    ) {
        let (origins, shorthand, identity) = known;
        let children = match &document.nodes()[node] {
            N::Mapping(entries) => entries
                .iter()
                .filter_map(|&(key, value)| {
                    let path = match &document.nodes()[key] {
                        _ if shorthand[key] => path.to_owned(),
                        N::Text(name) if Some(name.as_str()) == identity => return None,
                        N::Text(name) => crate::schema::join_spec_path(path, name),
                        _ => return None,
                    };
                    Some((path, value))
                })
                .collect::<Vec<_>>(),
            N::Sequence(items) => items
                .iter()
                .enumerate()
                .map(|(index, &item)| (format!("{path}[{index}]"), item))
                .collect(),
            _ => return,
        };
        for (path, value) in children {
            let origin = origins[value];
            let mut holder = layer;
            if origin.layer.is_some() && origin.layer != layer {
                out.push((path.clone(), origin));
                holder = origin.layer;
            }
            within(
                document,
                value,
                &path,
                holder,
                (origins, shorthand, None),
                out,
            );
        }
    }
    let identity = match declaration {
        resolution::Declaration::Intermediate(_) => Some("id"),
        resolution::Declaration::Column(_) => Some("name"),
        _ => None,
    };
    let path = declaration.spec_path();
    let origin = origins[node];
    let mut out = vec![(path.clone(), origin)];
    within(
        document,
        node,
        &path,
        origin.layer,
        (origins, shorthand, identity),
        &mut out,
    );
    out
}

#[derive(Debug)]
pub enum VersionedError<E> {
    Path(E),
    Document(DocumentError),
    Layer {
        layer: usize,
        error: NormalizationError,
    },
    /// The layer numbered `layer` lists in `clear` a value it cannot clear (LAYER-9).
    Clear {
        layer: usize,
        findings: Vec<SchemaDiagnostic>,
    },
    Copy {
        layer: usize,
        findings: Vec<SchemaDiagnostic>,
    },
    Producer {
        dataset: String,
    },
    /// The composed specification is not valid at the chain's version, a
    /// required field missing among them (LAYER-7, LAYER-12).
    Normalize(Box<FailureContext<NormalizationError>>),
    /// A live column reads a name no column declares, or the columns read
    /// each other in a cycle (LAYER-11, LAYER-13).
    Prune(Box<resolution::Error>),
}

impl<E> From<Rebase<E>> for VersionedError<E> {
    fn from(error: Rebase<E>) -> Self {
        match error {
            Rebase::Path(error) => Self::Path(error),
            Rebase::Document(error) => Self::Document(error),
        }
    }
}

fn clear_bases(document: &Document, bases: &mut Bases) {
    let Some(N::Sequence(entries)) = document
        .field(document.root(), "clear")
        .map(|list| &document.nodes()[list])
    else {
        return;
    };
    for &entry in entries {
        let N::Text(written) = &document.nodes()[entry] else {
            continue;
        };
        match SpecPath::parse(written).as_ref().map(SpecPath::keys) {
            Some([input, name, base]) if input == "input" && base == "relative_to" => {
                bases.inputs.insert(name.clone(), false);
            }
            Some([output, base]) if output == "output" && base == "relative_to" => {
                bases.output = false;
            }
            _ => {}
        }
    }
}

pub fn contributed_layers<R: Resolver>(
    schema: &SchemaStructure,
    chain: &VersionedChain,
    resolver: &mut R,
    producer: impl FnMut(
        &mut R,
        &Source,
        &str,
        &str,
        &[&Source],
    ) -> Option<crate::producer_contract::Contract>,
) -> Result<Vec<NormalizedDocument>, VersionedError<R::Error>> {
    let mut normalized = Vec::with_capacity(chain.layers.len());
    for (index, layer) in chain.layers.iter().enumerate() {
        let view = schema.at_version(layer.version);
        normalized.push(
            view.normalize_versioned_layer(&layer.document)
                .map_err(|error| VersionedError::Layer {
                    layer: index,
                    error,
                })?,
        );
    }
    crate::copy_expansion::expand(schema, chain, &mut normalized, resolver, producer)?;
    let entry = &chain.layers.last().expect("a chain holds its entry").source;
    // The final base of each input and of `output` is selected before any
    // contributing path is respelled; a cleared `relative_to` selects the
    // declaring layer again.
    let mut bases = Bases::default();
    for layer in &normalized {
        clear_bases(&layer.document, &mut bases);
        record_bases(&layer.document, &mut bases);
    }
    for (layer, written) in normalized.iter_mut().zip(&chain.layers) {
        layer.document = rebased(&layer.document, &written.source, entry, &bases, resolver)?;
    }
    Ok(normalized)
}

/// `producer` reads the output contract of the producing specification that a
/// copy entry copies columns from (SPEC-9): given `resolver`, the layer that
/// declares the link, the link as written, the input `dataset` it belongs to,
/// and the layers that count as being resolved while it is read, entry first.
/// The producer is read and resolved, never compiled or run (INPUT-10); it
/// returns `None` when it cannot be, keeps why, and the chain does not
/// resolve.
pub fn prepare_versioned<R: Resolver>(
    schema: &SchemaStructure,
    chain: &VersionedChain,
    resolver: &mut R,
    producer: impl FnMut(
        &mut R,
        &Source,
        &str,
        &str,
        &[&Source],
    ) -> Option<crate::producer_contract::Contract>,
) -> Result<ResolvedVersioned, VersionedError<R::Error>> {
    let normalized = contributed_layers(schema, chain, resolver, producer)?;
    let view = schema.at_version(chain.version);
    let mut composed = view
        .compose_versioned_layers(&normalized)
        .map_err(|error| match error {
            VersionedCompositionError::Clear { layer, findings } => {
                VersionedError::Clear { layer, findings }
            }
            VersionedCompositionError::Normalization(error) => VersionedError::Layer {
                layer: chain.layers.len() - 1,
                error,
            },
        })?;
    // The resolved specification records the newest version any layer
    // declares, written by the latest layer that declares it (P-VER-1).
    let newest = chain
        .layers
        .iter()
        .rposition(|layer| layer.version == chain.version)
        .expect("the chain's version is a layer's");
    let document = &composed.document;
    if let (Some(value), Some(written)) = (
        document.field(document.root(), "yamaa"),
        normalized[newest]
            .document
            .field(normalized[newest].document.root(), "yamaa"),
    ) {
        let mut nodes = document.nodes().to_vec();
        nodes[value] = N::Text(chain.version.to_string());
        composed.document =
            Document::new(nodes, document.root()).map_err(VersionedError::Document)?;
        composed.node_origins[value] = LayerNodeOrigin {
            layer: Some(newest),
            origin: SchemaOrigin {
                source: SchemaSource::Input,
                node: written,
                generated: false,
            },
        };
        for origin in &mut composed.provenance {
            if origin.path == "yamaa" {
                origin.layer = newest;
            }
        }
    }
    let composed_origins = composed
        .node_origins
        .iter()
        .map(|&original| {
            let Some(layer) = original.layer else {
                return original;
            };
            let mut origin = normalized[layer].origins[original.origin.node];
            origin.generated |= original.origin.generated;
            LayerNodeOrigin {
                layer: matches!(origin.source, SchemaSource::Input).then_some(layer),
                origin,
            }
        })
        .collect::<Vec<_>>();
    let composed_shorthand = composed
        .node_origins
        .iter()
        .map(|origin| {
            shorthand_key(
                &normalized,
                origin.layer.map(|input| CompositionOrigin {
                    input,
                    node: origin.origin.node,
                }),
            )
        })
        .collect::<Vec<_>>();
    let failed = |error: NormalizationError, document: Document, shorthand: &[bool]| {
        normalize_failure(error, document, shorthand, &composed.provenance, chain)
    };
    // Named windows expand, keeping unknown references for pruning; the strict
    // expansion refuses an unknown window and drops the definitions.
    let expanded = match view.expand_named_windows(&composed.document, false) {
        Ok(expanded) => expanded,
        Err(error) => return Err(failed(error, composed.document, &composed_shorthand)),
    };
    let expanded_origins = expanded
        .origins
        .iter()
        .map(|&node| composed_origins[node])
        .collect::<Vec<_>>();
    let expanded_shorthand = expanded
        .origins
        .iter()
        .map(|&node| composed_shorthand[node])
        .collect::<Vec<_>>();
    // A specification that names no parent and includes no fragment is one
    // layer, which keeps its declaration order; that order must be a
    // dependency order (COLUMN-5, LAYER-13, D33).
    let order = if chain.layers.len() > 1 {
        Order::Dependencies
    } else {
        Order::Declared
    };
    let lowered = crate::front_end::v1::spec::lower(&expanded.document, None);
    let resolution::Pruning {
        document: pruned,
        pruned: removed,
    } = resolution::prune_lowered(&expanded.document, lowered.spec(), order)
        .map_err(|error| VersionedError::Prune(Box::new(error)))?;
    let removed = removed
        .into_iter()
        .map(|declared| PrunedVersioned {
            writes: writes(
                &composed.document,
                expanded.origins[declared.node],
                &declared.declaration,
                &composed_origins,
                &composed_shorthand,
            ),
            declaration: declared.declaration,
            readers: declared.readers,
        })
        .collect();
    let pruned_origins = pruned
        .origins
        .iter()
        .map(|&origin| LayerNodeOrigin::through(origin, &expanded_origins))
        .collect::<Vec<_>>();
    let pruned_shorthand = pruned
        .origins
        .iter()
        .map(|origin| {
            matches!(origin.source, SchemaSource::Input) && expanded_shorthand[origin.node]
        })
        .collect::<Vec<_>>();
    let resolved = match view.normalize_resolved_root(&pruned.document) {
        Ok(resolved) => resolved,
        Err(error) => return Err(failed(error, pruned.document, &pruned_shorthand)),
    };
    let resolved_origins = resolved
        .origins
        .iter()
        .map(|&origin| LayerNodeOrigin::through(origin, &pruned_origins))
        .collect::<Vec<_>>();
    let strict = match view.expand_named_windows(&resolved.document, true) {
        Ok(strict) => strict,
        Err(error) => {
            let shorthand = resolved
                .origins
                .iter()
                .map(|origin| {
                    matches!(origin.source, SchemaSource::Input) && pruned_shorthand[origin.node]
                })
                .collect::<Vec<_>>();
            return Err(failed(error, resolved.document, &shorthand));
        }
    };
    Ok(ResolvedVersioned {
        origins: strict
            .origins
            .iter()
            .map(|&node| resolved_origins[node])
            .collect(),
        document: strict.document,
        provenance: composed.provenance,
        pruned: removed,
    })
}

/// A finding inside a value a layer wrote bare names it through its
/// shorthand, as the layer wrote it (P-CLR-2).
fn normalize_failure<E>(
    error: NormalizationError,
    document: Document,
    shorthand: &[bool],
    provenance: &[LayerProvenance],
    chain: &VersionedChain,
) -> VersionedError<E> {
    let error = match error {
        NormalizationError::Invalid(findings) => NormalizationError::Invalid(
            findings
                .into_iter()
                .map(|mut finding| {
                    finding.path = written_path(&document, &|key| shorthand[key], &finding.path);
                    finding
                })
                .collect(),
        ),
        error => error,
    };
    let retained = matches!(&error, NormalizationError::Invalid(_));
    VersionedError::Normalize(Box::new(FailureContext {
        error,
        input: retained.then_some(document),
        provenance: provenance.to_vec(),
        sources: chain
            .layers
            .iter()
            .map(|layer| layer.source.identity.clone())
            .collect(),
    }))
}
