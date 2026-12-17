//! The layers of a project file that names a `parent` (PROJECT-16), composed
//! root ancestor first, each after its `clear` (LAYER-5, LAYER-6, LAYER-9).
//! Each relative path a layer writes is respelled from the entry so that it
//! names the location beside the file that writes it (PROJECT-4, LAYER-10).
use crate::decoder::Decoder;
use crate::file_preparation::AliasCache;
use crate::inheritance::{self, Source};
use crate::inheritance_capture::{CapturedParent, SourceFailure};
use crate::language::LanguageVersion;
use crate::resolver::Resolver;
use crate::schema::{
    Document, DocumentNode as N, NormalizationError, SchemaDiagnostic, SchemaStructure,
    VersionedCompositionError,
};

#[derive(Debug)]
pub struct Composed<R> {
    pub document: Document,
    pub parents: Vec<CapturedParent<R>>,
    pub provenance: Vec<Contribution>,
}

/// The layer whose value a path holds: the latest layer that wrote it, unless
/// a later one replaced a value above it whole or cleared it (LAYER-9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contribution {
    pub path: String,
    pub source: String,
}

#[derive(Debug)]
pub enum Failure<E, X> {
    /// A parent could not be followed, read or admitted (LAYER-2, LAYER-3,
    /// LAYER-4).
    Traversal(inheritance::Error<SourceFailure<E, X>>),
    Clear {
        source: Source,
        document: Document,
        findings: Vec<SchemaDiagnostic>,
    },
    Path(E),
    /// The findings of the composed project address `document`.
    Normalize {
        document: Option<Document>,
        error: NormalizationError,
    },
    /// A `parent` the resolver refused as written, or a layer it would not
    /// respell, with the finding it classified (FILE-5, FILE-8, FILE-10,
    /// LAYER-10).
    Finding(Box<crate::diagnostic::Diagnostic>),
}

pub type Composition<R, D> = Result<
    Composed<<D as Decoder>::Raw>,
    Failure<<R as Resolver>::Error, <D as Decoder>::DocumentError>,
>;

/// The nodes of the relative paths a project layer writes that resolve from
/// the file that writes them (PROJECT-4), with analysis results files in `adam`
/// (DEFINE-32). A section's `stylesheet` and each document's `link` are
/// relative to the generated document instead, and are written as they are.
fn paths(document: &Document) -> Vec<usize> {
    let texts = |list: Option<usize>| match list.map(|node| &document.nodes()[node]) {
        Some(N::Sequence(items)) => items
            .iter()
            .copied()
            .filter(|&item| matches!(document.nodes()[item], N::Text(_)))
            .collect(),
        _ => Vec::new(),
    };
    let root = document.root();
    let mut paths = texts(document.field(root, "functions"));
    if let Some(N::Mapping(hosts)) = document
        .field(root, "environments")
        .map(|node| &document.nodes()[node])
    {
        paths.extend(
            hosts
                .iter()
                .filter_map(|&(_, host)| document.field(host, "lock")),
        );
    }
    paths.extend(texts(document.field(root, "codelists")));
    for section_name in ["sdtm", "adam", "send"] {
        if let Some(section) = document.field(root, section_name) {
            paths.extend(texts(document.field(section, "specs")));
            paths.extend(document.field(section, "define"));
            if section_name == "adam" {
                paths.extend(texts(document.field(section, "analysis_results")));
            }
        }
    }
    paths
}

/// Node indices are kept, so origins addressing the layer still hold.
fn rebased<R: Resolver, X>(
    document: &Document,
    source: &Source,
    entry: &Source,
    resolver: &mut R,
) -> Result<Document, Failure<R::Error, X>> {
    let mut nodes = document.nodes().to_vec();
    for node in paths(document) {
        if let N::Text(written) = &document.nodes()[node] {
            let path = resolver
                .rebase(source, entry, written)
                .map_err(Failure::Path)?;
            nodes[node] = N::Text(path);
        }
    }
    Document::new(nodes, document.root()).map_err(|error| Failure::Normalize {
        document: None,
        error: NormalizationError::Document(error),
    })
}

pub fn compose<R: Resolver, D: Decoder>(
    schema: &SchemaStructure,
    reads: LanguageVersion,
    entry: Source,
    document: Document,
    resolver: &mut R,
    decoder: &mut D,
) -> Composition<R, D> {
    // Each parent is captured by the spelling that located it, and a refusal
    // the resolver classified is its finding, as for a specification's
    // layers.
    let mut aliases = AliasCache::new(resolver);
    compose_through(schema, reads, entry, document, &mut aliases, decoder).map_err(|failure| {
        match aliases.refused(failure) {
            crate::file_preparation::Error::PreparationFinding { diagnostic, .. } => {
                Failure::Finding(diagnostic)
            }
            crate::file_preparation::Error::Preparation(failure) => failure,
            _ => unreachable!("a refused composition keeps its failure"),
        }
    })
}

fn compose_through<R: Resolver, D: Decoder>(
    schema: &SchemaStructure,
    reads: LanguageVersion,
    entry: Source,
    document: Document,
    resolver: &mut R,
    decoder: &mut D,
) -> Composition<R, D> {
    let inheritance::Traversal { chain, parents } =
        inheritance::traverse_project(schema, reads, entry.clone(), document, resolver, decoder)
            .map_err(Failure::Traversal)?;
    let mut normalized = Vec::with_capacity(chain.layers.len());
    for layer in &chain.layers {
        let mut written = schema
            .at_version(layer.version)
            .normalize_versioned_layer(&layer.document)
            .map_err(|error| Failure::Normalize {
                document: None,
                error,
            })?;
        // The entry's paths are already written from the entry.
        if layer.source.identity != entry.identity {
            written.document = rebased(&written.document, &layer.source, &entry, resolver)?;
        }
        normalized.push(written);
    }
    let view = schema.at_version(chain.version);
    let composed = view
        .compose_versioned_layers(&normalized)
        .map_err(|error| match error {
            VersionedCompositionError::Clear { layer, findings } => {
                let layer = &chain.layers[layer];
                Failure::Clear {
                    source: layer.source.clone(),
                    document: layer.document.clone(),
                    findings,
                }
            }
            VersionedCompositionError::Normalization(error) => Failure::Normalize {
                document: None,
                error,
            },
        })?;
    // The composed project records the newest version any layer declares
    // (P-VER-1).
    let mut nodes = composed.document.nodes().to_vec();
    if let Some(version) = composed.document.field(composed.document.root(), "yamaa") {
        nodes[version] = N::Text(chain.version.to_string());
    }
    let document =
        Document::new(nodes, composed.document.root()).map_err(|error| Failure::Normalize {
            document: None,
            error: NormalizationError::Document(error),
        })?;
    // Requiredness and defaults apply to the composed project (LAYER-7).
    let complete = view
        .normalize_root(&document)
        .map_err(|error| Failure::Normalize {
            document: Some(document.clone()),
            error,
        })?;
    let provenance = composed
        .provenance
        .iter()
        .map(|origin| Contribution {
            path: origin.path.clone(),
            source: chain.layers[origin.layer].source.identity.clone(),
        })
        .collect();
    Ok(Composed {
        document: complete.document,
        parents,
        provenance,
    })
}
