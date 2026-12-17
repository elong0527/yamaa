//! The decoder port. The adapters implement it with the YAML reader, the shipped
//! closures and the CSV, Parquet, SAS and ODM codecs; core holds no codec.
use crate::{
    producer_contract::Contract,
    project_environment::LockKind,
    project_preparation::{DecodeTarget, Source},
    schema::{Document, SchemaStructure},
    specification::{SourceDeclaration, SourceInterpretation},
    table::{TableAccess, TableSchema},
};
use std::{any::Any, num::NonZeroUsize, ops::Range};

pub type RangeDecode<'a, T, E> = Box<dyn Fn(Range<usize>) -> Result<T, E> + Sync + 'a>;

/// Each request reads only the bytes it is given, applies its own physical
/// limits before it allocates, and returns a value that owns its storage.
pub trait Decoder {
    type Raw;
    type Admitted;
    type DocumentError;
    type Error;
    type Table: TableAccess;
    fn raw(&mut self, identity: &str, bytes: &[u8]) -> Result<Self::Raw, Self::DocumentError>;
    fn raw_document(raw: &Self::Raw) -> &Document;
    fn admitted(
        &mut self,
        source: Source,
        target: DecodeTarget,
    ) -> Result<Self::Admitted, Self::DocumentError>;
    fn admitted_document(admitted: &Self::Admitted) -> &Document;
    fn admitted_source(admitted: &Self::Admitted) -> &Source;
    /// The 1.0 closure a project file was admitted against and its document
    /// as written, against which a project file that names a `parent`
    /// composes its layers (PROJECT-16).
    fn admitted_layers(_admitted: &Self::Admitted) -> Option<(&SchemaStructure, &Document)> {
        None
    }
    fn lock(&mut self, source: &Source) -> Option<LockKind>;
    /// Applies the declared interpretation and any linked producer contract
    /// before value conversion.
    fn table(
        &mut self,
        source: &SourceDeclaration,
        bytes: &[u8],
        interpretation: SourceInterpretation,
        contract: Option<&Contract>,
    ) -> Result<Self::Table, Self::Error>;
    fn served_table(
        &mut self,
        _source: &SourceDeclaration,
        _table: &(dyn Any + Send + Sync),
        _interpretation: SourceInterpretation,
        _contract: Option<&Contract>,
    ) -> Option<Result<Self::Table, Self::Error>> {
        None
    }
    /// The schema of a captured input this decoder can read by partition, read
    /// from its header or footer alone: the fields [`Self::table`] gives the
    /// table when it finds nothing.
    fn partition_schema(
        &mut self,
        _source: &SourceDeclaration,
        _bytes: &[u8],
        _interpretation: SourceInterpretation,
    ) -> Option<TableSchema> {
        None
    }
    /// Scan one captured input by partition (#3792), `partitions` being
    /// `(rows, threads)`: decode each partition of about `rows` records once
    /// and give it to `visit` on the calling thread, in order, with the
    /// position of its first record among the input's records (#3830). A
    /// partition is kept for [`Self::partition`] while the partitions kept
    /// hold no more than `rows` records together (#4212). Up to `threads`
    /// partitions may decode at once (#4220). Every finding [`Self::table`]
    /// reports is reported in the same order and with the same context,
    /// whatever the threads. The table returned holds no record.
    #[allow(clippy::type_complexity)]
    fn partitioned(
        &mut self,
        _source: &SourceDeclaration,
        _bytes: &[u8],
        _interpretation: SourceInterpretation,
        _contract: Option<&Contract>,
        _partitions: (NonZeroUsize, NonZeroUsize),
        _visit: &mut dyn FnMut(&Self::Table, usize),
    ) -> Option<Result<Self::Table, Self::Error>> {
        None
    }
    /// The scan found every finding, so this finds none.
    fn partition(
        &mut self,
        _scanned: &Self::Table,
        source: &SourceDeclaration,
        _bytes: &[u8],
        _interpretation: SourceInterpretation,
        _contract: Option<&Contract>,
        _range: Range<usize>,
    ) -> Result<Self::Table, Self::Error> {
        unreachable!("{} was not scanned by partition", source.name)
    }
    /// Decode ranges as [`Self::partition`] does, from any thread (#4193), so
    /// the partitions of a run decode on the threads that derive them.
    fn shared_partition<'a>(
        &self,
        _scanned: &'a Self::Table,
        _source: &'a SourceDeclaration,
        _bytes: &'a [u8],
        _interpretation: SourceInterpretation,
        _contract: Option<&'a Contract>,
    ) -> Option<RangeDecode<'a, Self::Table, Self::Error>> {
        None
    }
    /// Whether a failed input is an ingestion finding, after which the
    /// remaining declared inputs still decode. A resource, transport or
    /// opaque boundary failure ends the attempt.
    fn continue_after(&self, error: &Self::Error) -> bool;
}
