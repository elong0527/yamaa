//! CDISC ODM XML clinical items read into the fixed clinical-item table,
//! enabled by the default `odm` feature. The columns, options and refusals
//! belong to `yamaa_core::odm_items`.
//!
//! Every refusal reports one issue ([`Error::issue`]); a file the host cannot
//! read is the opaque resource refusal (#3030 D73, D158).
#[cfg(feature = "odm")]
mod archive;
#[cfg(feature = "odm")]
mod items;
#[cfg(feature = "odm")]
mod source;
#[cfg(feature = "odm")]
mod xml;

use crate::{
    column_table::ColumnTable,
    host_resources::Resolver,
    public_table::{PublicTable, TableError},
};
use std::{path::Path, sync::Arc};
use yamaa_core::{diagnostic::Diagnostic, odm_items::Options};

#[derive(Debug)]
pub enum Error {
    Unavailable,
    Resource(crate::file_resources::Error),
    Read(yamaa_core::odm_items::Error),
    Table(TableError),
}

impl From<yamaa_core::odm_items::Error> for Error {
    fn from(error: yamaa_core::odm_items::Error) -> Self {
        Self::Read(error)
    }
}

impl Error {
    /// Whether the document itself is refused, as one of ODM-1's
    /// `source_odm_*` conditions.
    pub fn refuses_document(&self) -> bool {
        use yamaa_core::odm_items::Error as R;
        matches!(self, Self::Read(refusal) if !matches!(refusal, R::Option { .. } | R::Io { .. }))
    }

    /// `source` is named as the caller gave it. A path that reaches no regular
    /// file fails as any caller's own path does (FILE-7, FILE-8, FILE-11).
    pub fn issue(&self, source: &str) -> Option<Diagnostic> {
        match self {
            Self::Unavailable | Self::Table(_) => None,
            Self::Resource(error) => {
                Some(crate::file_resources::caller_read_failure(source, error))
            }
            Self::Read(refusal) => Some(
                yamaa_core::diagnostic::OdmReadFinding {
                    refusal,
                    path: source,
                    dataset: None,
                }
                .diagnostic(),
            ),
        }
    }
}

/// The file is a caller path, captured once through the local file resolver:
/// its parent is selected and the file must be a regular file, never a link.
#[cfg(feature = "odm")]
pub fn read(path: &Path, options: &Options) -> Result<PublicTable, Error> {
    source::read(path, options)
}

#[cfg(feature = "odm")]
pub fn read_with_resolver(
    resolver: Arc<dyn Resolver>,
    source: &str,
    options: &Options,
) -> Result<PublicTable, Error> {
    source::read_with_resolver(resolver, source, options)
}

/// The bytes are the document itself: nothing is sniffed, so an archive is
/// read as XML and refused as such (INPUT-1, ODM-1).
#[cfg(feature = "odm")]
pub fn read_input(bytes: &[u8]) -> Result<ColumnTable, Error> {
    source::read_input(bytes)
}

/// A refusal raised inside a byte source while the XML tokenizer pulls from
/// it travels as an `io::Error` payload and maps back to the refusal.
#[cfg(feature = "odm")]
#[derive(Clone, Debug)]
enum Fault {
    Archive(&'static str),
    Limit(yamaa_core::odm_items::Limit),
    Character { position: u64, value: u32 },
    Ascii { position: u64, value: u8 },
    Encoding(&'static str),
}

#[cfg(feature = "odm")]
impl Fault {
    fn into_io(self) -> std::io::Error {
        std::io::Error::other(self)
    }

    fn into_error(self) -> yamaa_core::odm_items::Error {
        use yamaa_core::odm_items::Error;
        match self {
            Self::Archive(reason) => Error::Archive { reason },
            Self::Limit(limit) => Error::Limit(limit),
            Self::Character { position, value } => Error::Malformed {
                position,
                reason: format!("invalid XML character U+{value:04X}"),
            },
            Self::Ascii { position, value } => Error::Malformed {
                position,
                reason: format!("US-ASCII XML contains non-ASCII byte 0x{value:02X}"),
            },
            Self::Encoding(encoding) => Error::Encoding {
                encoding: encoding.into(),
            },
        }
    }

    fn from_io(error: &std::io::Error) -> yamaa_core::odm_items::Error {
        match error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Self>())
        {
            Some(fault) => fault.clone().into_error(),
            None => yamaa_core::odm_items::Error::Io {
                reason: error.to_string(),
            },
        }
    }
}

#[cfg(feature = "odm")]
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.clone().into_error())
    }
}

#[cfg(feature = "odm")]
impl std::error::Error for Fault {}

#[cfg(not(feature = "odm"))]
pub fn read(_path: &Path, _options: &Options) -> Result<PublicTable, Error> {
    Err(Error::Unavailable)
}

#[cfg(not(feature = "odm"))]
pub fn read_with_resolver(
    _resolver: Arc<dyn Resolver>,
    _source: &str,
    _options: &Options,
) -> Result<PublicTable, Error> {
    Err(Error::Unavailable)
}

#[cfg(not(feature = "odm"))]
pub fn read_input(_bytes: &[u8]) -> Result<ColumnTable, Error> {
    Err(Error::Unavailable)
}
