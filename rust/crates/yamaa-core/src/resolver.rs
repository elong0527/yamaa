use crate::{
    diagnostic::Diagnostic, inheritance::SourceError, resource::ResourceFailure,
    specification::SourceDeclaration,
};
use std::{any::Any, sync::Arc};

pub type Located = crate::inheritance::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    Parent,
    /// A mapping dictionary, or the producer a `schema` link names.
    Resource,
    Project(crate::project_preparation::Kind),
}

#[derive(Clone, Copy, Debug)]
pub enum Name<'a> {
    Input(&'a SourceDeclaration),
    /// The file a caller names, from the scope's base, or a specification a
    /// project's section lists, as the project file `declaring` writes it.
    Entry {
        declaring: Option<&'a str>,
        written: &'a str,
    },
    Written {
        file: File,
        declaring: &'a str,
        written: &'a str,
    },
    Located {
        file: File,
        source: &'a Located,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    Resource,
    /// Bytes the caller already holds, such as an artifact an earlier
    /// specification of a project run produced.
    Generated,
    /// A caller-owned frame supplied for one declared input alias.
    Memory,
}

#[derive(Clone)]
pub struct Captured {
    /// Empty when the resolver served a table.
    pub bytes: Arc<[u8]>,
    /// Whether this capture took a new snapshot, rather than reading one the
    /// scope already held or bytes the caller holds.
    pub created: bool,
    pub origin: Origin,
    /// Served in place of bytes, owned independently of host handles; the
    /// decoder admits it as it admits bytes.
    pub table: Option<Arc<dyn Any + Send + Sync>>,
}

impl Captured {
    pub fn resource(bytes: Arc<[u8]>, created: bool) -> Self {
        Self {
            bytes,
            created,
            origin: Origin::Resource,
            table: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    /// A cause with a finding of its own (FILE-4 to FILE-10).
    Resource(ResourceFailure),
    Unreadable,
}

impl Failure {
    pub fn resource(self) -> Option<ResourceFailure> {
        match self {
            Self::Resource(failure) => Some(failure),
            Self::Unreadable => None,
        }
    }

    /// A parent that cannot be read is unavailable (LAYER-2).
    pub fn unavailable(self) -> bool {
        matches!(
            self,
            Self::Unreadable
                | Self::Resource(ResourceFailure::Missing | ResourceFailure::NotRegularFile)
        )
    }
}

/// Inspection reads no bytes and holds no snapshot. A capture holds its bytes
/// for the scope: a later capture of the same resource, by any name that
/// reaches it, reads the same bytes or fails as changed (FILE-9, FILE-10).
/// Implementations return their own errors unchanged; the engine learns a
/// failure's cause only from [`Resolver::failure`].
pub trait Resolver {
    type Error;
    fn inspect(&mut self, name: Name<'_>) -> Result<Located, Self::Error>;
    fn capture(&mut self, name: Name<'_>) -> Result<Captured, Self::Error>;
    /// `None` when the error stays opaque: a host's own error, an
    /// interruption, or a refusal the engine reports where it reads the file.
    fn failure(&self, name: Name<'_>, error: &Self::Error) -> Option<Failure>;
    /// A user interrupt ends the attempt at once.
    fn is_interrupt(&self, _error: &Self::Error) -> bool {
        false
    }
    /// Respell the path `written` that the layer `layer` writes so that it
    /// names the same location from the entry `entry` (LAYER-10). Lexical:
    /// nothing is inspected or opened.
    fn rebase(
        &mut self,
        layer: &Located,
        entry: &Located,
        written: &str,
    ) -> Result<String, Self::Error>;
    /// The finding for a rebase refused because of where the layer lies, or
    /// `None` when the refusal stays opaque.
    fn rebase_failure(
        &self,
        _error: &Self::Error,
        _layer: &Located,
        _entry: &Located,
        _written: &str,
    ) -> Option<Diagnostic> {
        None
    }
}

pub fn source_error<R: Resolver + ?Sized>(
    resolver: &R,
    name: Name<'_>,
    error: R::Error,
) -> SourceError<R::Error> {
    if resolver
        .failure(name, &error)
        .is_some_and(Failure::unavailable)
    {
        SourceError::Unavailable
    } else {
        SourceError::Raised(error)
    }
}

pub fn bytes(captured: Captured) -> Vec<u8> {
    captured.bytes.to_vec()
}
