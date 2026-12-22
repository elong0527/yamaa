//! Decode a specification's held sources into tables, whole or by partition,
//! for the decoder port.
use crate::{
    column_table::ColumnTable,
    csv_source::{self, TextTableError},
    dataset_result::DatasetError,
};
use yamaa_core::specification::{BindError, PrepareError, SourceDeclaration};
#[derive(Debug)]
pub enum Error {
    ResourceLimit(crate::resource_diagnostics::Refusal),
    /// Memory refused a reservation the read made before building what it
    /// reserved for (LIMIT-2).
    Allocation {
        spec_paths: Vec<String>,
    },
    Prepare(PrepareError),
    Source(TextTableError),
    TypedSource(crate::typed_csv::Error),
    ParquetSource(crate::parquet_source::Error),
    SasSource(crate::sas_source::Error),
    /// The Dataset-JSON profiles' read (DSJSON-1).
    DatasetJsonSource(crate::dataset_json_source::Error),
    Ordinal(yamaa_core::source_ordinal::Error),
    OdmFields(Vec<yamaa_core::odm_source::SchemaError>),
    OdmValues(Vec<yamaa_core::odm_source::MissingValues>),
    /// The ODM XML profile's read (ODM-1), or a build without its reader.
    OdmSource(crate::odm_xml::Error),
    ProducerContract(yamaa_core::producer_contract::Error),
    ProducerMetadata(yamaa_core::diagnostic::Diagnostic),
    FrameType(yamaa_core::diagnostic::Diagnostic),
    Sources(Vec<(SourceDeclaration, Error)>),
    Bind(BindError),
    Execution(DatasetError),
}

/// A linked artifact's stored fields, in order and with their decoded types,
/// must equal the producing specification's output contract (INPUT-11). The
/// generated ordinal is appended only after this comparison.
fn stored_contract(
    source: &SourceDeclaration,
    contract: &yamaa_core::producer_contract::Contract,
    table: &ColumnTable,
) -> Result<(), Error> {
    use yamaa_core::table::TableAccess;
    let fields = table
        .schema()
        .columns()
        .iter()
        .map(|field| (field.name.as_str(), field.kind))
        .collect::<Vec<_>>();
    match contract
        .validate_typed_fields(&source.name, &fields)
        .map_err(Error::ProducerContract)?
    {
        Some(diagnostic) => Err(Error::ProducerMetadata(diagnostic)),
        None => Ok(()),
    }
}

/// A frame stands in for the declared dataset, so each `types` entry names a
/// column of the declared type (INPUT-5).
pub(crate) fn decode_frame(
    source: &SourceDeclaration,
    table: ColumnTable,
    interpretation: yamaa_core::specification::SourceInterpretation,
    contract: Option<&yamaa_core::producer_contract::Contract>,
) -> Result<ColumnTable, Error> {
    let table = admitted_frame(source, table, interpretation, contract)?;
    crate::source_ordinal::append(source, empty_string_convention(source, table)?)
}

/// The fields a run reads of an unlinked input served as `table`, with every
/// finding [`decode_frame`] makes of them. It converts no text and builds no
/// ordinal; only a column of another type than declared is asked whether it
/// holds a value, as a wholly missing one takes the declared type (INPUT-5).
/// None when `table` is not a table of this engine.
pub fn served_schema(
    source: &SourceDeclaration,
    table: &(dyn std::any::Any + Send + Sync),
    interpretation: yamaa_core::specification::SourceInterpretation,
) -> Option<Result<yamaa_core::table::TableSchema, Error>> {
    use yamaa_core::table::TableAccess;
    table.downcast_ref::<ColumnTable>().map(|table| {
        let table = admitted_frame(source, table.clone(), interpretation, None)?;
        with_ordinal(source, table.schema().clone())
    })
}

/// `schema` followed by the ordinal field `source` declares, if any.
fn with_ordinal(
    source: &SourceDeclaration,
    schema: yamaa_core::table::TableSchema,
) -> Result<yamaa_core::table::TableSchema, Error> {
    match yamaa_core::source_ordinal::prepare(source, &schema, 0).map_err(Error::Ordinal)? {
        Some(ordinal) => Ok(ordinal.schema().clone()),
        None => Ok(schema),
    }
}

/// A frame held to its input's declarations, before any value is converted.
fn admitted_frame(
    source: &SourceDeclaration,
    table: ColumnTable,
    interpretation: yamaa_core::specification::SourceInterpretation,
    contract: Option<&yamaa_core::producer_contract::Contract>,
) -> Result<ColumnTable, Error> {
    // A linked artifact's declared types are its producer's contract; compare
    // the whole stored field list before any single declared field.
    if let Some(contract) = contract {
        stored_contract(source, contract, &table)?;
    }
    yamaa_core::typed_csv::PreparedTypes::new(&source.types)
        .map_err(|error| typed_source_error(crate::typed_csv::Error::Typing(error)))?;
    let mut table = table;
    for (name, kind) in &source.types {
        let index = frame_position(&table, name).ok_or_else(|| {
            typed_source_error(crate::typed_csv::Error::Typing(
                yamaa_core::typed_csv::Error::UnknownField {
                    field: name.clone(),
                },
            ))
        })?;
        table = declared_kind(source, table, index, *kind)?;
    }
    let odm = interpretation == yamaa_core::specification::SourceInterpretation::Odm;
    // An input whose declarations decide every stored field is held to them,
    // as `check()` binds them (CSV-18, ODM-1); an `odm` read's input is held
    // by its projection, and a linked one by its contract.
    let stored = (!odm && contract.is_none())
        .then(|| source.stored_fields(interpretation))
        .flatten();
    match stored {
        Some(stored) => held(source, table, &stored),
        None if odm => project_odm(table),
        None => Ok(table),
    }
}

fn frame_position(table: &ColumnTable, name: &str) -> Option<usize> {
    use yamaa_core::table::TableAccess;
    table
        .schema()
        .columns()
        .iter()
        .position(|field| field.name == name)
}

/// The frame column at `index` in its declared type `kind`: unchanged when
/// the frame admitted that type, missing in it when the column holds no
/// value, and otherwise refused as the frame's type (INPUT-5).
fn declared_kind(
    source: &SourceDeclaration,
    table: ColumnTable,
    index: usize,
    kind: yamaa_core::value::ColumnType,
) -> Result<ColumnTable, Error> {
    use yamaa_core::table::TableAccess;
    let column = &table.schema().columns()[index];
    if column.kind == kind {
        return Ok(table);
    }
    if !table.column(index).holds_no_value() {
        return Err(Error::FrameType(yamaa_core::diagnostic::input_frame_type(
            &source.name,
            &column.name,
            kind,
            column.kind,
        )));
    }
    let missing = crate::column_table::Column::missing(kind, table.row_count());
    table
        .retyped(index, missing)
        .map_err(|error| Error::Source(TextTableError::Table(error)))
}

/// A frame standing in for an input whose declarations decide every field
/// it stores (`stored`), held to them: each such field it holds, in stored
/// order and of its declared type, and no other column, so a read of any
/// other field is refused as `check()` refuses it.
fn held(
    source: &SourceDeclaration,
    table: ColumnTable,
    stored: &[(String, Option<yamaa_core::value::ColumnType>)],
) -> Result<ColumnTable, Error> {
    use yamaa_core::table::{TableAccess, TableSchema};
    let mut table = table;
    let mut indices = Vec::new();
    for (name, kind) in stored {
        let Some(index) = frame_position(&table, name) else {
            continue;
        };
        if let Some(kind) = kind {
            table = declared_kind(source, table, index, *kind)?;
        }
        indices.push(index);
    }
    let columns = indices
        .iter()
        .map(|&index| table.schema().columns()[index].clone())
        .collect();
    let schema = TableSchema::new(columns).map_err(|_| {
        Error::Source(TextTableError::Table(
            crate::column_table::TableError::SchemaMismatch { batch: 0 },
        ))
    })?;
    table
        .project(schema, &indices)
        .map_err(|error| Error::Source(TextTableError::Table(error)))
}

pub fn decode_source(
    source: &SourceDeclaration,
    bytes: &[u8],
    interpretation: yamaa_core::specification::SourceInterpretation,
    contract: Option<&yamaa_core::producer_contract::Contract>,
) -> Result<ColumnTable, Error> {
    let odm = interpretation == yamaa_core::specification::SourceInterpretation::Odm;
    let table = match source.profile {
        yamaa_core::specification::SourceProfile::Parquet => decode_parquet(source, bytes, odm)?,
        yamaa_core::specification::SourceProfile::Xport
        | yamaa_core::specification::SourceProfile::Sas7bdat => {
            let table = crate::sas_source::parse(bytes, source).map_err(Error::SasSource)?;
            if odm {
                project_odm(table)?
            } else {
                table
            }
        }
        yamaa_core::specification::SourceProfile::DatasetJson
        | yamaa_core::specification::SourceProfile::DatasetNdjson => {
            // Each column's `dataType` types its field, which a `types`
            // entry may narrow (DSJSON-2); the profile applies the
            // empty-string convention as it reads each text (DSJSON-3).
            let table = crate::dataset_json_source::parse(bytes, source)
                .map_err(Error::DatasetJsonSource)?;
            if odm {
                project_odm(table)?
            } else {
                table
            }
        }
        yamaa_core::specification::SourceProfile::OdmXml => {
            let table = crate::odm_xml::read_input(bytes).map_err(Error::OdmSource)?;
            let table = if odm { project_odm(table)? } else { table };
            empty_string_convention(source, table)?
        }
        yamaa_core::specification::SourceProfile::Csv => {
            // Admit declared types before scanning, retaining raw producer header
            // validation before any typed cell conversion.
            let types = yamaa_core::typed_csv::PreparedTypes::new(&source.types)
                .map_err(|error| typed_source_error(crate::typed_csv::Error::Typing(error)))?;
            // The input's declaration decides whether the source begins with
            // a byte-order mark (CSV-10) and whether it is read as positional
            // text (CSV-18).
            let parsed = csv_source::parse_layout(
                bytes,
                source.byte_order_mark,
                source.fixed_width.as_ref(),
            )
            .map_err(|error| Error::Source(TextTableError::Csv(error)))?;
            if odm {
                let binding = odm_header(&parsed.names)?;
                odm_records(parsed, &binding)?
            } else {
                producer_header(source, contract, &parsed.names)?;
                crate::typed_csv::convert(parsed, types, leading_records(source))
                    .map_err(typed_source_error)?
            }
        }
    };
    if let Some(contract) = contract {
        stored_contract(source, contract, &table)?;
    }
    crate::source_ordinal::append(source, table)
}

/// The records of a csv source before its first data record, as a reading
/// finding counts them (CSV-16, CSV-18): the header, or a positional
/// source's skipped lines.
fn leading_records(source: &SourceDeclaration) -> usize {
    source.fixed_width.as_ref().map_or(1, |layout| layout.skip)
}

/// The ODM fields a CSV header stores (NAME-8), all read as text.
fn odm_header(names: &[String]) -> Result<yamaa_core::odm_source::FieldBinding, Error> {
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    yamaa_core::odm_source::bind_fields(&names, |_| Some(yamaa_core::value::ColumnType::Str))
        .map_err(Error::OdmFields)
}

fn odm_records(
    parsed: csv_source::CsvSource,
    binding: &yamaa_core::odm_source::FieldBinding,
) -> Result<ColumnTable, Error> {
    let projected = csv_source::CsvSource {
        names: yamaa_core::odm_source::FIELDS
            .iter()
            .map(|name| (*name).into())
            .collect(),
        records: parsed
            .records
            .into_iter()
            .map(|mut row| {
                binding
                    .stored()
                    .iter()
                    .map(|&column| row[column].take())
                    .collect()
            })
            .collect(),
    };
    crate::typed_csv::convert(
        projected,
        yamaa_core::typed_csv::PreparedTypes::new(&[]).expect("fixed text declarations"),
        0,
    )
    .map_err(typed_source_error)
}

fn producer_header(
    source: &SourceDeclaration,
    contract: Option<&yamaa_core::producer_contract::Contract>,
    names: &[String],
) -> Result<(), Error> {
    let Some(contract) = contract else {
        return Ok(());
    };
    let header = names.iter().map(String::as_str).collect::<Vec<_>>();
    match contract
        .validate_header(&source.name, &header)
        .map_err(Error::ProducerContract)?
    {
        Some(diagnostic) => Err(Error::ProducerMetadata(diagnostic)),
        None => Ok(()),
    }
}

/// An input read by partition (#3792): what its scan admitted, holding no
/// record, from which any range of its records decodes again (#3830).
pub struct Scanned {
    pub schema: yamaa_core::table::TableSchema,
    pub records: usize,
    /// The record ranges admitted separately by the scan. Decoding a report
    /// must not combine them into a table with larger text offsets.
    pub partitions: Vec<std::ops::Range<usize>>,
    source: SourceDeclaration,
    reader: Reader,
}

/// The partitions of a Parquet input its scan decoded and kept for the
/// run's partitions (#4212): the first ones, while together they hold no
/// more records than one partition of the run (LIMIT-3). The run holds a
/// partition decoded anyway, so keeping one costs no more than the read by
/// partition holds (#3830).
#[derive(Default)]
pub struct Kept {
    tables: std::sync::Mutex<Vec<KeptTable>>,
}

struct KeptTable {
    start: usize,
    table: ColumnTable,
    taken: usize,
}

impl Kept {
    fn offer(&mut self, start: usize, table: &ColumnTable, fits: impl Fn(usize) -> bool) {
        use yamaa_core::table::TableAccess;
        let tables = self
            .tables
            .get_mut()
            .unwrap_or_else(|poison| poison.into_inner());
        let records = tables
            .iter()
            .map(|kept| kept.table.row_count())
            .sum::<usize>();
        let follows = tables.last().map_or(start == 0, |kept| {
            kept.start + kept.table.row_count() == start
        });
        let rows = table.row_count();
        if rows > 0 && follows && fits(records + rows) {
            tables.push(KeptTable {
                start,
                table: table.clone(),
                taken: 0,
            });
        }
    }

    /// A table all of whose records have been taken is no longer kept.
    fn take(&self, range: &std::ops::Range<usize>) -> Vec<Taken> {
        use yamaa_core::table::TableAccess;
        let mut tables = self
            .tables
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut taken = Vec::new();
        tables.retain_mut(|kept| {
            let end = kept.start + kept.table.row_count();
            let (from, to) = (range.start.max(kept.start), range.end.min(end));
            if from >= to {
                return true;
            }
            kept.taken += to - from;
            taken.push((
                kept.start,
                kept.table.clone(),
                from - kept.start..to - kept.start,
            ));
            kept.taken < kept.table.row_count()
        });
        taken
    }
}

/// A kept table's records a range takes: the table's first record among
/// the input's, the table, and the rows of it the range holds.
type Taken = (usize, ColumnTable, std::ops::Range<usize>);

enum Reader {
    Csv {
        offsets: csv_source::Offsets,
        odm: Option<yamaa_core::odm_source::FieldBinding>,
    },
    Parquet(crate::parquet_source::Scanned),
}

/// The first of the findings a read by partition makes once its profile has
/// decoded every partition: the ordering stage the whole read checks first,
/// then the earliest partition (#3830).
struct First(Option<((u8, usize), Error)>);

impl First {
    fn offer(&mut self, stage: u8, partition: usize, error: Error) {
        if self
            .0
            .as_ref()
            .is_none_or(|(at, _)| (stage, partition) < *at)
        {
            self.0 = Some(((stage, partition), error));
        }
    }
}

/// The checks the whole read makes once its profile has decoded the whole
/// table, in their order.
const CONVENTION: u8 = 0;
const CONTRACT: u8 = 1;
const ORDINAL: u8 = 2;

/// Scan `source`'s held bytes by partition (#3792): a CSV source in
/// partitions of `rows` records, and a Parquet source in runs of whole row
/// groups of at most `rows` records, a larger row group being a partition of
/// its own. Each partition's table is decoded once, given to `visit` on the
/// calling thread, in order, and dropped (#3830). A Parquet source's
/// partitions decode up to `threads` at once (#4220). `None` for any other
/// profile, which is read whole.
///
/// Every finding [`decode_source`] reports is reported in the same order, at
/// the same record, row and field, and with the same context: the CSV scan
/// reads every record before any converts, records convert in order, and the
/// checks the whole read makes after converting wait until every partition
/// has converted. Only the text-offset bound of each column differs: each
/// partition, not the whole table, is admitted within it.
pub(crate) fn scan_partitions(
    source: &SourceDeclaration,
    bytes: &[u8],
    interpretation: yamaa_core::specification::SourceInterpretation,
    contract: Option<&yamaa_core::producer_contract::Contract>,
    (rows, threads): (std::num::NonZeroUsize, std::num::NonZeroUsize),
    visit: &mut dyn FnMut(&ColumnTable, usize),
) -> Option<Result<(Scanned, Kept), Error>> {
    use yamaa_core::specification::SourceProfile;
    use yamaa_core::table::TableAccess;
    let odm = interpretation == yamaa_core::specification::SourceInterpretation::Odm;
    let mut first = First(None);
    let mut kept = Kept::default();
    let mut schema = None;
    let mut admitted = Vec::new();
    let mut partition = 0usize;
    // A Parquet partition's table comes with the empty-string convention
    // applied, on the thread that built it (#4220), or with the convention's
    // finding.
    let mut finish = |converted: Result<ColumnTable, Error>, start: usize, first: &mut First| {
        let table = match converted {
            Ok(table) => table,
            Err(error) => {
                first.offer(CONVENTION, partition, error);
                partition += 1;
                return;
            }
        };
        if partition == 0 {
            if let Some(contract) = contract {
                if let Err(error) = stored_contract(source, contract, &table) {
                    first.offer(CONTRACT, partition, error);
                }
            }
        }
        match crate::source_ordinal::append_at(source, table, start) {
            Ok(table) => {
                admitted.push(start..start + table.row_count());
                if schema.is_none() {
                    schema = Some(table.schema().clone());
                }
                if first.0.is_none() {
                    visit(&table, start);
                    if source.profile == SourceProfile::Parquet {
                        kept.offer(start, &table, |records| records <= rows.get());
                    }
                }
            }
            Err(error) => first.offer(ORDINAL, partition, error),
        }
        partition += 1;
    };
    let (reader, records) = match source.profile {
        SourceProfile::Csv => {
            let scanned = (|| {
                let types = yamaa_core::typed_csv::PreparedTypes::new(&source.types)
                    .map_err(|error| typed_source_error(crate::typed_csv::Error::Typing(error)))?;
                let partitions = csv_source::scan_layout(
                    bytes,
                    source.byte_order_mark,
                    source.fixed_width.as_ref(),
                    rows,
                )
                .map_err(|error| Error::Source(TextTableError::Csv(error)))?;
                let binding = if odm {
                    Some(odm_header(partitions.names())?)
                } else {
                    producer_header(source, contract, partitions.names())?;
                    None
                };
                let mut start = 0usize;
                for index in 0..partitions.len() {
                    let records = partitions
                        .records(index)
                        .map_err(|error| Error::Source(TextTableError::Csv(error)))?;
                    // Records convert in order, so the first that does not
                    // convert is the whole read's.
                    let table = match &binding {
                        Some(binding) => odm_records(records, binding)?,
                        None => crate::typed_csv::convert(
                            records,
                            types,
                            start + leading_records(source),
                        )
                        .map_err(typed_source_error)?,
                    };
                    let count = table.row_count();
                    finish(Ok(table), start, &mut first);
                    start += count;
                }
                Ok((
                    Reader::Csv {
                        offsets: partitions.offsets(),
                        odm: binding,
                    },
                    start,
                ))
            })();
            match scanned {
                Ok(scanned) => scanned,
                Err(error) => return Some(Err(error)),
            }
        }
        SourceProfile::Parquet => {
            let mut start = 0usize;
            let convention = |table| empty_string_convention(source, table);
            let mut visited = |converted: Result<ColumnTable, Error>, at: usize| {
                // A partition the convention refuses ends the scan, whose
                // records are then not needed.
                if let Ok(table) = &converted {
                    start = at + table.row_count();
                }
                finish(converted, at, &mut first);
            };
            let scanned = crate::parquet_source::scan(
                bytes,
                odm,
                (rows, threads),
                (&convention, &mut visited),
            );
            match scanned {
                Ok(scanned) => (Reader::Parquet(scanned), start),
                Err(error) => return Some(Err(parquet_error(error))),
            }
        }
        SourceProfile::Xport
        | SourceProfile::Sas7bdat
        | SourceProfile::OdmXml
        | SourceProfile::DatasetJson
        | SourceProfile::DatasetNdjson => return None,
    };
    if let Some((_, error)) = first.0 {
        return Some(Err(error));
    }
    Some(Ok((
        Scanned {
            schema: schema.expect("a scan reads at least one partition"),
            records,
            partitions: admitted,
            source: source.clone(),
            reader,
        },
        kept,
    )))
}

/// The records `kept` holds are taken from the tables the scan kept (#4212).
/// When the joined records do not admit as one table, the range decodes again
/// whole, so it gives what [`decode_range`] gives, finding and all.
pub fn decode_partition(
    scanned: &Scanned,
    kept: &Kept,
    bytes: &[u8],
    range: std::ops::Range<usize>,
) -> Result<ColumnTable, Error> {
    let taken = kept.take(&range);
    if taken.is_empty() {
        return decode_range(scanned, bytes, range);
    }
    match joined(scanned, bytes, range.clone(), taken) {
        Some(table) => Ok(table),
        None => decode_range(scanned, bytes, range),
    }
}

fn joined(
    scanned: &Scanned,
    bytes: &[u8],
    range: std::ops::Range<usize>,
    taken: Vec<Taken>,
) -> Option<ColumnTable> {
    use yamaa_core::table::TableAccess;
    let mut parts = Vec::with_capacity(taken.len() + 2);
    let mut at = range.start;
    let decoded = |records: std::ops::Range<usize>| {
        let table = decode_range(scanned, bytes, records).ok()?;
        let rows = 0..table.row_count();
        Some((table, rows))
    };
    for (start, table, rows) in taken {
        if start + rows.start > at {
            parts.push(decoded(at..start + rows.start)?);
        }
        at = start + rows.end;
        parts.push((table, rows));
    }
    if at < range.end {
        parts.push(decoded(at..range.end)?);
    }
    if let [(table, rows)] = &parts[..] {
        if *rows == (0..table.row_count()) {
            return Some(table.clone());
        }
    }
    ColumnTable::concat(parts).ok()
}

/// Decode records `range` of an input [`scan_partitions`] scanned, from the
/// same held bytes (#3830): its table as the whole read gives those
/// records, its generated ordinal their positions in the whole source.
pub fn decode_range(
    scanned: &Scanned,
    bytes: &[u8],
    range: std::ops::Range<usize>,
) -> Result<ColumnTable, Error> {
    let source = &scanned.source;
    let table = match &scanned.reader {
        Reader::Csv { offsets, odm } => {
            let records = offsets
                .records(bytes, source.byte_order_mark, range.clone())
                .map_err(|error| Error::Source(TextTableError::Csv(error)))?;
            match odm {
                Some(binding) => odm_records(records, binding)?,
                None => {
                    let types = yamaa_core::typed_csv::PreparedTypes::new(&source.types).map_err(
                        |error| typed_source_error(crate::typed_csv::Error::Typing(error)),
                    )?;
                    crate::typed_csv::convert(records, types, range.start + leading_records(source))
                        .map_err(typed_source_error)?
                }
            }
        }
        Reader::Parquet(parquet) => empty_string_convention(
            source,
            crate::parquet_source::decode_range(parquet, range.clone()).map_err(parquet_error)?,
        )?,
    };
    crate::source_ordinal::append_at(source, table, range.start)
}

/// The schema `source`'s held bytes decode to, read from a CSV source's
/// header or a Parquet source's footer alone (#3792). `None` for any other
/// profile, or a header or footer that does not read, whose source is read
/// whole.
pub(crate) fn source_schema(
    source: &SourceDeclaration,
    bytes: &[u8],
    interpretation: yamaa_core::specification::SourceInterpretation,
) -> Option<yamaa_core::table::TableSchema> {
    use yamaa_core::specification::SourceProfile;
    matches!(source.profile, SourceProfile::Csv | SourceProfile::Parquet)
        .then(|| header_schema(source, bytes, interpretation).ok())
        .flatten()
}

/// Where the part of `content` that [`header_schema`] reads ends: after a
/// delimited source's header, a positional source's skipped lines (CSV-18) or
/// the first line of newline-delimited Dataset-JSON. It is the length of
/// `content` where that part may go on past it, and for any other profile,
/// whose reader checks the file as a whole.
pub fn header_end(
    source: &SourceDeclaration,
    content: &[u8],
    interpretation: yamaa_core::specification::SourceInterpretation,
) -> usize {
    use yamaa_core::specification::{SourceInterpretation, SourceProfile};
    match (source.profile, &source.fixed_width) {
        (SourceProfile::Csv, Some(layout)) => csv_source::positional_start(content, layout),
        (SourceProfile::Csv, None) => csv_source::header_end(content),
        (SourceProfile::DatasetNdjson, _) if interpretation != SourceInterpretation::Odm => {
            crate::dataset_json_source::first_line_end(content)
        }
        _ => content.len(),
    }
}

/// The schema `source`'s held bytes decode to, read from what names and types
/// its fields and never from a record: a CSV header, a Parquet footer, the
/// variable list of a SAS file or the `columns` of a Dataset-JSON file. A
/// finding is one [`decode_source`] reports of the same bytes, unless one in
/// the records comes first.
pub fn header_schema(
    source: &SourceDeclaration,
    bytes: &[u8],
    interpretation: yamaa_core::specification::SourceInterpretation,
) -> Result<yamaa_core::table::TableSchema, Error> {
    use yamaa_core::specification::SourceProfile;
    use yamaa_core::table::TableAccess;
    let odm = interpretation == yamaa_core::specification::SourceInterpretation::Odm;
    let bytes = &bytes[..header_end(source, bytes, interpretation)];
    let schema = match source.profile {
        SourceProfile::Parquet => {
            crate::parquet_source::schema(bytes, odm).map_err(parquet_error)?
        }
        SourceProfile::Xport | SourceProfile::Sas7bdat if !odm => {
            crate::sas_source::schema(bytes, source).map_err(Error::SasSource)?
        }
        SourceProfile::DatasetJson | SourceProfile::DatasetNdjson if !odm => {
            crate::dataset_json_source::schema(bytes, source).map_err(Error::DatasetJsonSource)?
        }
        // A CSV header alone decodes as the whole source does, to no records.
        // The other fields are the profile's or the ODM interpretation's own.
        _ => {
            return decode_source(source, bytes, interpretation, None)
                .map(|table| table.schema().clone())
        }
    };
    with_ordinal(source, schema)
}

pub(crate) fn typed_source_error(error: crate::typed_csv::Error) -> Error {
    match error {
        crate::typed_csv::Error::Csv(error) => Error::Source(TextTableError::Csv(error)),
        crate::typed_csv::Error::Table(error) => Error::Source(TextTableError::Table(error)),
        error => Error::TypedSource(error),
    }
}

fn project_odm(table: ColumnTable) -> Result<ColumnTable, Error> {
    use yamaa_core::table::{Column, TableAccess, TableSchema};
    let columns = table.schema().columns();
    let names = columns
        .iter()
        .map(|column| column.name.as_str())
        .collect::<Vec<_>>();
    let binding = yamaa_core::odm_source::bind_fields(&names, |field| Some(columns[field].kind))
        .map_err(Error::OdmFields)?;
    let schema = TableSchema::new(
        yamaa_core::odm_source::FIELDS
            .iter()
            .map(|name| Column {
                name: (*name).into(),
                kind: yamaa_core::value::ColumnType::Str,
            })
            .collect(),
    )
    .map_err(|_| Error::SasSource(crate::sas_source::Error::Internal))?;
    table
        .project(schema, binding.stored())
        .map_err(|error| Error::Source(TextTableError::Table(error)))
}

fn decode_parquet(
    source: &SourceDeclaration,
    bytes: &[u8],
    odm: bool,
) -> Result<ColumnTable, Error> {
    use crate::parquet_source;
    let table = if odm {
        parquet_source::parse_odm(bytes)
    } else {
        parquet_source::parse(bytes)
    }
    .map_err(parquet_error)?;
    // All strings were admitted by the bounded codec.
    empty_string_convention(source, table)
}

fn parquet_error(error: crate::parquet_source::Error) -> Error {
    match error {
        crate::parquet_source::Error::OdmFields(fields) => Error::OdmFields(fields),
        error => Error::ParquetSource(error),
    }
}

/// Apply the dataset's empty-string convention after the profile decodes, so
/// equal logical input yields equal values whichever transport carried it.
fn empty_string_convention(
    source: &SourceDeclaration,
    table: ColumnTable,
) -> Result<ColumnTable, Error> {
    use crate::column_table::Column;
    let replaced = table.replaced(|column| match column {
        Column::Str(text) => text
            .missing_where(|value| source.text_is_missing(value))
            .map(Column::Str),
        _ => None,
    });
    match replaced {
        None => Ok(table),
        Some(table) => table.map_err(|error| Error::Source(TextTableError::Table(error))),
    }
}

/// The partitions a scan keeps for the run (#4212): the seam is `Kept`,
/// whose tables no read by partition exposes.
#[cfg(test)]
mod kept_tests {
    use super::*;
    use yamaa_core::table::{Column as Field, TableAccess, TableSchema};

    fn records(range: std::ops::Range<usize>) -> ColumnTable {
        let schema = TableSchema::new(vec![Field {
            name: "ID".into(),
            kind: yamaa_core::value::ColumnType::Int,
        }])
        .unwrap();
        let ids = range.clone().map(|id| Some(id as i64)).collect();
        ColumnTable::new(
            schema,
            vec![crate::column_table::Column::Int(ids)],
            range.len(),
        )
        .unwrap()
    }

    /// Partitions of 4, 4 and 2 records offered within 8 records: the
    /// first two are kept, the third is not, and neither is one that does
    /// not follow them; past a first partition that does not fit, none is
    /// kept. A table is no longer kept once its every record is taken, so a
    /// range taken again finds none.
    #[test]
    fn a_scan_keeps_its_first_partitions_within_the_budget_until_the_run_takes_them() {
        let mut kept = Kept::default();
        for range in [0..4, 4..8, 8..10, 12..13] {
            kept.offer(range.start, &records(range), |records| records <= 8);
        }
        let taken = |kept: &Kept, range| {
            kept.take(&range)
                .into_iter()
                .map(|(start, table, rows)| (start, table.row_count(), rows))
                .collect::<Vec<_>>()
        };
        type Case = (
            std::ops::Range<usize>,
            Vec<(usize, usize, std::ops::Range<usize>)>,
        );
        let cases: [Case; 5] = [
            (0..3, vec![(0, 4, 0..3)]),
            (3..6, vec![(0, 4, 3..4), (4, 4, 0..2)]),
            (0..3, vec![]),
            (6..10, vec![(4, 4, 2..4)]),
            (4..8, vec![]),
        ];
        for (range, expected) in cases {
            assert_eq!(taken(&kept, range.clone()), expected, "records {range:?}");
        }
        assert!(
            kept.tables.lock().unwrap().is_empty(),
            "every kept table taken"
        );
        let mut late = Kept::default();
        for range in [0..9, 9..12] {
            late.offer(range.start, &records(range), |records| records <= 8);
        }
        assert!(
            late.tables.lock().unwrap().is_empty(),
            "no partition after one that does not fit"
        );
    }
}

/// The budget a scan keeps partitions within (#4212): the seam is
/// `scan_partitions`, whose kept tables no read by partition exposes.
#[cfg(all(test, feature = "parquet"))]
mod kept_scan_tests {
    use super::*;
    use arrow_array::{Int64Array, RecordBatch};
    use arrow_schema::{DataType, Field, Schema};
    use parquet::{arrow::ArrowWriter, file::properties::WriterProperties};
    use yamaa_core::specification::{SourceInterpretation, SourceProfile};
    use yamaa_core::table::TableAccess;

    fn declaration(profile: SourceProfile) -> SourceDeclaration {
        SourceDeclaration {
            name: "SRC".into(),
            path: match profile {
                SourceProfile::Parquet => "input.parquet".into(),
                _ => "input.csv".into(),
            },
            types: vec![("ID".into(), yamaa_core::value::ColumnType::Int)],
            profile,
            encoding: None,
            byte_order_mark: false,
            fixed_width: None,
            empty_string_present: false,
            ordinal: None,
        }
    }

    fn fifteen() -> Vec<u8> {
        let schema =
            std::sync::Arc::new(Schema::new(vec![Field::new("ID", DataType::Int64, true)]));
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![std::sync::Arc::new(Int64Array::from_iter_values(1..=15))],
        )
        .unwrap();
        let properties = WriterProperties::builder()
            .set_max_row_group_size(3)
            .build();
        let mut bytes = Vec::new();
        let mut writer = ArrowWriter::try_new(&mut bytes, schema, Some(properties)).unwrap();
        writer.write(&batch).unwrap();
        writer.close().unwrap();
        bytes
    }

    fn kept(
        profile: SourceProfile,
        bytes: &[u8],
        (rows, threads): (usize, usize),
    ) -> Vec<(usize, usize)> {
        let count = |count| std::num::NonZeroUsize::new(count).unwrap();
        let declaration = declaration(profile);
        let scanned = scan_partitions(
            &declaration,
            bytes,
            SourceInterpretation::Ordinary,
            None,
            (count(rows), count(threads)),
            &mut |_, _| {},
        );
        let (_, kept) = scanned
            .expect("a scan by partition")
            .expect("an admitted input");
        let tables = kept.tables.into_inner().unwrap();
        tables
            .iter()
            .map(|kept| (kept.start, kept.table.row_count()))
            .collect()
    }

    /// A Parquet input's partitions take whole row groups of three while
    /// they fit in a partition's records, and the scan keeps the first
    /// partitions while together they hold no more than one partition's
    /// records, whether the scan runs on one thread or on four (#4220). A CSV
    /// input's partitions are all decoded again, so its scan keeps none.
    #[test]
    fn a_scan_keeps_a_parquet_inputs_first_partitions_up_to_one_partitions_records() {
        let parquet = fifteen();
        let csv = (1..=15).fold(String::from("ID\n"), |text, id| format!("{text}{id}\n"));
        // A label, the input, its partitions' records, the kept tables.
        type Case<'a> = (&'a str, SourceProfile, &'a [u8], usize, Vec<(usize, usize)>);
        let cases: [Case; 5] = [
            (
                "Parquet in partitions of 6",
                SourceProfile::Parquet,
                &parquet,
                6,
                vec![(0, 6)],
            ),
            (
                "Parquet in partitions of 3",
                SourceProfile::Parquet,
                &parquet,
                3,
                vec![(0, 3)],
            ),
            (
                "Parquet in partitions of 9",
                SourceProfile::Parquet,
                &parquet,
                9,
                vec![(0, 9)],
            ),
            (
                "Parquet in one partition",
                SourceProfile::Parquet,
                &parquet,
                15,
                vec![(0, 15)],
            ),
            (
                "CSV in partitions of 6",
                SourceProfile::Csv,
                csv.as_bytes(),
                6,
                vec![],
            ),
        ];
        for (label, profile, bytes, rows, expected) in cases {
            for threads in [1, 4] {
                assert_eq!(
                    kept(profile, bytes, (rows, threads)),
                    expected,
                    "{label}, {threads} threads"
                );
            }
        }
    }
}

/// Host frames decode as their input declares: the empty-string convention
/// and the `odm` projection.
#[cfg(all(test, feature = "arrow"))]
mod frame_tests {
    use super::*;
    use arrow_array::{ArrayRef, LargeStringArray, RecordBatch, StringArray, StringViewArray};
    use arrow_schema::{Field, Schema};
    use std::sync::Arc;
    use yamaa_core::{
        specification::{SourceInterpretation, SourceProfile},
        table::{TableAccess, ValueRef},
        value::ColumnType,
    };

    fn source(empty_string_present: bool) -> SourceDeclaration {
        SourceDeclaration {
            name: "SRC".into(),
            path: "input.parquet".into(),
            types: vec![],
            profile: SourceProfile::Parquet,
            encoding: None,
            byte_order_mark: false,
            fixed_width: None,
            empty_string_present,
            ordinal: None,
        }
    }

    fn frame(columns: Vec<(&str, ArrayRef)>) -> ColumnTable {
        let schema = Arc::new(Schema::new(
            columns
                .iter()
                .map(|(name, array)| Field::new(*name, array.data_type().clone(), true))
                .collect::<Vec<_>>(),
        ));
        let arrays = columns.into_iter().map(|(_, array)| array).collect();
        let batch = RecordBatch::try_new(schema.clone(), arrays).unwrap();
        crate::arrow_bridge::import_public_stream(crate::arrow_bridge::export_stream(
            schema,
            vec![batch],
        ))
        .unwrap()
    }

    #[test]
    fn frames_apply_the_declared_convention_to_every_text_layout() {
        let values = vec![Some(""), Some("x"), None];
        for array in [
            Arc::new(StringArray::from(values.clone())) as ArrayRef,
            Arc::new(LargeStringArray::from(values.clone())),
            Arc::new(StringViewArray::from(values.clone())),
        ] {
            let kind = array.data_type().clone();
            let missing = decode_frame(
                &source(false),
                frame(vec![("S", array.clone())]),
                SourceInterpretation::Ordinary,
                None,
            )
            .unwrap();
            assert_eq!(missing.cell(0, 0).unwrap(), ValueRef::Missing, "{kind}");
            assert_eq!(missing.cell(1, 0).unwrap(), ValueRef::Str("x"), "{kind}");
            assert_eq!(missing.cell(2, 0).unwrap(), ValueRef::Missing, "{kind}");
            let present = decode_frame(
                &source(true),
                frame(vec![("S", array)]),
                SourceInterpretation::Ordinary,
                None,
            )
            .unwrap();
            assert_eq!(present.cell(0, 0).unwrap(), ValueRef::Str(""), "{kind}");
            assert_eq!(present.cell(2, 0).unwrap(), ValueRef::Missing, "{kind}");
        }
    }

    /// A header check reads of a frame what a run decodes of it: the declared
    /// type of a wholly missing column, the ordinal field, and the same
    /// refusals. It builds no ordinal, so a frame that claims more records
    /// than memory holds still gives its fields.
    #[test]
    fn a_served_schema_is_the_decoded_frames_without_building_a_value() {
        let declared = |types: &[(&str, ColumnType)], ordinal: Option<&str>| SourceDeclaration {
            types: types
                .iter()
                .map(|(name, kind)| ((*name).into(), *kind))
                .collect(),
            ordinal: ordinal.map(Into::into),
            ..source(false)
        };
        let text = |value| Arc::new(StringArray::from(vec![value, None])) as ArrayRef;
        let held = frame(vec![("S", text(Some(""))), ("N", text(None))]);
        let ordinary = SourceInterpretation::Ordinary;
        let served = |source: &SourceDeclaration, table: &ColumnTable| {
            served_schema(source, table, ordinary)
                .unwrap()
                .map(|schema| {
                    let fields = schema.columns().iter();
                    fields
                        .map(|field| (field.name.clone(), field.kind))
                        .collect::<Vec<_>>()
                })
                .map_err(|error| format!("{error:?}"))
        };
        let of = |fields: &[(&str, ColumnType)]| {
            Ok(fields
                .iter()
                .map(|(name, kind)| (String::from(*name), *kind))
                .collect::<Vec<_>>())
        };
        assert_eq!(
            served(&declared(&[("N", ColumnType::Int)], Some("ROW")), &held),
            of(&[
                ("S", ColumnType::Str),
                ("N", ColumnType::Int),
                ("ROW", ColumnType::Int),
            ]),
            "a wholly missing column and an ordinal"
        );
        for (label, source) in [
            ("mistyped", declared(&[("S", ColumnType::Int)], None)),
            ("absent", declared(&[("T", ColumnType::Int)], None)),
            ("collision", declared(&[], Some("S"))),
        ] {
            let refused = decode_frame(&source, held.clone(), ordinary, None).unwrap_err();
            assert_eq!(
                served(&source, &held),
                Err(format!("{refused:?}")),
                "{label}"
            );
        }
        let schema = yamaa_core::table::TableSchema::new(vec![]).unwrap();
        let claimed = ColumnTable::new(schema, vec![], usize::MAX / 2).unwrap();
        let source = declared(&[], Some("ROW"));
        assert!(matches!(
            decode_frame(&source, claimed.clone(), ordinary, None),
            Err(Error::Allocation { .. })
        ));
        assert_eq!(served(&source, &claimed), of(&[("ROW", ColumnType::Int)]));
    }

    /// An `odm` read binds the eleven fields by name, ignoring ASCII case
    /// (NAME-8).
    #[test]
    fn an_odm_frame_binds_the_eleven_canonical_fields_whatever_their_case_and_layout() {
        use yamaa_core::odm_source::FIELDS;
        let names = FIELDS
            .iter()
            .rev()
            .map(|name| name.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let columns = names
            .iter()
            .map(|name| {
                let values = LargeStringArray::from(vec![Some(format!("{name}-1"))]);
                (name.as_str(), Arc::new(values) as ArrayRef)
            })
            .collect();
        let table = decode_frame(
            &source(false),
            frame(columns),
            SourceInterpretation::Odm,
            None,
        )
        .unwrap();
        let fields = table
            .schema()
            .columns()
            .iter()
            .map(|column| (column.name.as_str(), column.kind))
            .collect::<Vec<_>>();
        assert_eq!(fields, FIELDS.map(|name| (name, ColumnType::Str)));
        for (column, name) in FIELDS.iter().enumerate() {
            let expected = format!("{}-1", name.to_ascii_lowercase());
            assert_eq!(
                table.cell(0, column).unwrap(),
                ValueRef::Str(&expected),
                "{name}"
            );
        }
    }
}

#[cfg(test)]
mod width_tests {
    use super::*;
    use yamaa_core::{
        specification::SourceProfile,
        table::{TableAccess, ValueRef},
        value::ColumnType,
    };

    #[test]
    #[cfg(feature = "parquet")]
    fn parquet_decode_admits_small_groups_beyond_prior_group_and_metadata_frontiers() {
        use arrow_array::{Int64Array, RecordBatch};
        use arrow_schema::{DataType, Field, Schema};
        use parquet::arrow::ArrowWriter;
        use std::sync::Arc;

        let source = SourceDeclaration {
            name: "SRC".into(),
            path: "input.parquet".into(),
            types: vec![],
            profile: SourceProfile::Parquet,
            encoding: None,
            byte_order_mark: false,
            fixed_width: None,
            empty_string_present: false,
            ordinal: None,
        };
        let schema = Arc::new(Schema::new(vec![Field::new("ID", DataType::Int64, true)]));
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![Arc::new(Int64Array::from_iter_values(0..5000))],
        )
        .unwrap();
        let properties = crate::storage_api::writer_properties_max_rows(1);
        let mut bytes = Vec::new();
        let mut writer = ArrowWriter::try_new(&mut bytes, schema, Some(properties)).unwrap();
        // One row per write still yields one row group per row; a single
        // 5,000-row write makes the writer recurse once per group it splits
        // out and overflows the test thread.
        for row in 0..batch.num_rows() {
            writer.write(&batch.slice(row, 1)).unwrap();
        }
        writer.close().unwrap();
        let table = decode_parquet(&source, &bytes, false).unwrap();
        assert_eq!(table.row_count(), 5000);
        assert_eq!(table.cell(0, 0).unwrap(), ValueRef::Int(0));
        assert_eq!(table.cell(4999, 0).unwrap(), ValueRef::Int(4999));
    }

    #[test]
    #[cfg(feature = "parquet")]
    fn parquet_decode_admits_source_fields_past_the_former_column_limit() {
        use arrow_array::{ArrayRef, RecordBatch, StringArray};
        use arrow_schema::{DataType, Field, Schema};
        use parquet::arrow::ArrowWriter;
        use std::sync::Arc;

        let source = SourceDeclaration {
            name: "SRC".into(),
            path: "input.parquet".into(),
            types: vec![],
            profile: SourceProfile::Parquet,
            encoding: None,
            byte_order_mark: false,
            fixed_width: None,
            empty_string_present: false,
            ordinal: None,
        };
        // 1,025 fields, past the former 1,024-column limit (#4773).
        let width = 1_025;
        let schema = Arc::new(Schema::new(
            (0..width)
                .map(|column| Field::new(format!("F{column:04}"), DataType::Utf8, true))
                .collect::<Vec<_>>(),
        ));
        let value = Arc::new(StringArray::from(vec!["x"])) as ArrayRef;
        let batch = RecordBatch::try_new(schema.clone(), vec![value; width]).unwrap();
        let mut bytes = Vec::new();
        let mut writer = ArrowWriter::try_new(&mut bytes, schema, None).unwrap();
        writer.write(&batch).unwrap();
        writer.close().unwrap();
        let table = decode_source(
            &source,
            &bytes,
            yamaa_core::specification::SourceInterpretation::Ordinary,
            None,
        )
        .unwrap();
        assert_eq!(table.schema().columns().len(), 1_025);
        assert_eq!(table.cell(0, 1_024).unwrap(), ValueRef::Str("x"));
    }

    #[test]
    fn csv_decode_admits_typed_and_untyped_fields_past_the_former_column_limit() {
        // 1,025 fields, past the former 1,024-column limit (#4773).
        let names = (0..1_025)
            .map(|column| format!("F{column:04}"))
            .collect::<Vec<_>>();
        let bytes = format!("{}\n{}\n", names.join(","), vec!["x"; 1_025].join(","));
        for typed in [false, true] {
            let source = SourceDeclaration {
                name: "SRC".into(),
                path: "input.csv".into(),
                types: if typed {
                    names
                        .iter()
                        .map(|name| (name.clone(), ColumnType::Str))
                        .collect()
                } else {
                    vec![]
                },
                profile: SourceProfile::Csv,
                encoding: None,
                byte_order_mark: false,
                fixed_width: None,
                empty_string_present: false,
                ordinal: None,
            };
            let table = decode_source(
                &source,
                bytes.as_bytes(),
                yamaa_core::specification::SourceInterpretation::Ordinary,
                None,
            )
            .unwrap();
            assert_eq!(table.schema().columns().len(), 1_025, "typed: {typed}");
            assert_eq!(
                table.cell(0, 1_024).unwrap(),
                ValueRef::Str("x"),
                "typed: {typed}"
            );
        }
    }
}
