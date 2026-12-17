//! The native column reader (#3878): each admitted column chunk's pages,
//! read to their values as parquet 55.2.0's column reader read them, so that
//! a file reads to the same values, or is refused, as it was then.
//!
//! Admission (`framing`, `compression`, `payload`) has decoded and checked
//! every page by the time a chunk is read here. A data page of no values ends
//! the read that loads it, so one that a read loads first ends the chunk
//! there, and the chunk is refused for its missing records.
use super::closed_profile;
use super::compact::{self, Value};
use super::compression;
use super::footer::{Footer, Leaf};
use super::format::{Codec, Encoding, Physical};
use super::framing::{Page, Payload};
use super::payload;
use super::reader::Error;
use super::{delta, rle, shape};
use yamaa_core::limits::Limits;

const RESERVED_RECORDS: usize = 1 << 20;

/// The records one read of the column reader asks for.
const BATCH: usize = 256;
/// The repetition levels its decoder reads at a time.
const LEVELS: usize = 1024;

/// What one read of row groups holds beside its pages, within the source
/// file limit (`Limits::SOURCE_BYTES`), refused as `source_bytes` before
/// anything is reserved for it. A short run can declare levels by the
/// billion, and a dictionary or a delta's prefixes can repeat values far
/// past their page's bytes.
#[derive(Clone, Copy, Debug, Default)]
struct Budget {
    held: usize,
    /// The values the chunk being read has repeated or extended so far.
    staged: usize,
}

impl Budget {
    /// `None`, a size past the platform's, is refused without one.
    fn admit(&self, bytes: Option<usize>) -> Result<(), Error> {
        let bytes = bytes.ok_or(yamaa_core::limits::LimitExceeded {
            resource: "source_bytes",
            limit: Limits::SOURCE_BYTES,
            actual: None,
        })?;
        Limits::source_extension(self.held + self.staged, bytes)?;
        Ok(())
    }

    fn hold(&mut self, bytes: Option<usize>) -> Result<(), Error> {
        self.admit(bytes)?;
        self.held += bytes.expect("admitted bytes");
        Ok(())
    }

    fn stage(&mut self, bytes: Option<usize>) -> Result<(), Error> {
        self.admit(bytes)?;
        self.staged += bytes.expect("admitted bytes");
        Ok(())
    }

    fn slots(leaf: &Leaf, slots: usize) -> Option<usize> {
        slots
            .checked_mul(stored_width(leaf))?
            .checked_add(slots.div_ceil(8))
    }

    fn admit_chunk(&self, leaf: &Leaf, levels: usize, keep: bool) -> Result<(), Error> {
        let level = |maximum: i16| if maximum > 0 { 2 } else { 0 };
        let each = level(leaf.max_definition)
            + level(leaf.max_repetition)
            + stored_width(leaf)
            + usize::from(keep);
        self.admit(levels.checked_mul(each))
    }
}

fn stored_width(leaf: &Leaf) -> usize {
    match leaf.physical {
        Physical::Int32 | Physical::Int64 | Physical::Float | Physical::Double => width(leaf),
        Physical::ByteArray => std::mem::size_of::<usize>(),
        _ => 0,
    }
}

/// `Discard` is a column the table does not keep, whose pages are read and
/// their values dropped.
#[derive(Debug, PartialEq)]
pub(super) enum Column {
    Int32(Stored<i32>),
    Int64(Stored<i64>),
    Float(Stored<f32>),
    Double(Stored<f64>),
    Bytes(Binary),
    Discard,
}

pub(super) type Stored<T> = crate::columns::Values<T>;

impl Column {
    fn new(leaf: &Leaf, rows: usize) -> Result<Self, Error> {
        fn room<T: Copy + Default>(rows: usize) -> Stored<T> {
            Stored::from_parts(
                Vec::with_capacity(rows),
                crate::columns::Validity::default(),
            )
            .expect("no slots")
        }
        Ok(match leaf.physical {
            Physical::Int32 => Self::Int32(room(rows)),
            Physical::Int64 => Self::Int64(room(rows)),
            Physical::Float => Self::Float(room(rows)),
            Physical::Double => Self::Double(room(rows)),
            Physical::ByteArray => {
                let mut binary = Binary::default();
                binary.offsets.reserve(rows);
                Self::Bytes(binary)
            }
            _ => return Err(Error::Malformed),
        })
    }
}

/// Byte array values in one arena: value `i` is
/// `data[offsets[i]..offsets[i + 1]]`, and a missing value holds no bytes.
#[derive(Debug, PartialEq)]
pub(super) struct Binary {
    offsets: Vec<usize>,
    data: Vec<u8>,
    validity: crate::columns::Validity,
}

impl Default for Binary {
    fn default() -> Self {
        Self {
            offsets: vec![0],
            data: Vec::new(),
            validity: crate::columns::Validity::default(),
        }
    }
}

impl Binary {
    #[cfg(test)]
    pub(super) fn push(&mut self, value: Option<&[u8]>) {
        self.validity.push(value.is_some());
        self.data.extend_from_slice(value.unwrap_or_default());
        self.offsets.push(self.data.len());
    }

    pub(super) fn text(self) -> Option<crate::columns::Text> {
        crate::columns::Text::from_utf8_parts(self.offsets, self.data, self.validity)
    }

    pub(super) fn bytes(&self) -> usize {
        self.data.len()
    }
}

/// The present values of one page, a dictionary or a chunk, of a byte
/// array type, end to end: value `i` ends at `ends[i]`.
#[derive(Debug, Default)]
struct Arena {
    data: Vec<u8>,
    ends: Vec<usize>,
}

impl Arena {
    fn len(&self) -> usize {
        self.ends.len()
    }

    fn push(&mut self, value: &[u8]) {
        self.data.extend_from_slice(value);
        self.ends.push(self.data.len());
    }

    /// A short value is copied as a whole word of its arena, then cut to its
    /// length, which copies without a call.
    fn repeat(
        &mut self,
        from: &Arena,
        (index, count): (usize, usize),
        budget: &mut Budget,
    ) -> Result<(), Error> {
        const WORD: usize = 16;
        let start = index.checked_sub(1).map_or(0, |before| from.ends[before]);
        let end = from.ends[index];
        let length = end - start;
        budget.stage((length + std::mem::size_of::<usize>()).checked_mul(count))?;
        self.ends.reserve(count);
        self.data.reserve(length * count);
        match from.data.get(start..start + WORD) {
            Some(word) if length <= WORD => {
                let word: [u8; WORD] = word.try_into().expect("a word");
                for _ in 0..count {
                    let at = self.data.len();
                    self.data.extend_from_slice(&word);
                    self.data.truncate(at + length);
                    self.ends.push(at + length);
                }
            }
            _ => {
                for _ in 0..count {
                    self.push(&from.data[start..end]);
                }
            }
        }
        Ok(())
    }

    fn append(&mut self, other: Arena) {
        if self.ends.is_empty() && self.data.is_empty() {
            *self = other;
            return;
        }
        let base = self.data.len();
        self.data.extend_from_slice(&other.data);
        self.ends.extend(other.ends.iter().map(|end| base + end));
    }
}

/// The decoded bodies of a run of the file's pages, as their admission
/// decoded them (`reader::Runs::admit`), so that the column reader does not
/// decode a page twice.
pub(super) struct Bodies {
    first: usize,
    bodies: Vec<Vec<u8>>,
}

impl Bodies {
    pub(super) fn new(first: usize, bodies: Vec<Vec<u8>>) -> Self {
        Self { first, bodies }
    }

    fn get(&self, page: usize) -> Option<&[u8]> {
        let index = page.checked_sub(self.first)?;
        self.bodies.get(index).map(Vec::as_slice)
    }
}

/// A kept column's values, as each fixed-width value's little-endian bytes
/// or as byte arrays, or only how many there are, for a physical type that no
/// kept column holds.
#[derive(Debug)]
enum Values {
    Fixed { width: usize, bytes: Vec<u8> },
    Bytes(Arena),
    Count(usize),
}

impl Values {
    fn len(&self) -> usize {
        match self {
            Self::Fixed { width, bytes } => bytes.len() / width,
            Self::Bytes(values) => values.len(),
            Self::Count(count) => *count,
        }
    }

    fn empty(leaf: &Leaf) -> Self {
        match leaf.physical {
            Physical::Int32 | Physical::Int64 | Physical::Float | Physical::Double => Self::Fixed {
                width: width(leaf),
                bytes: Vec::new(),
            },
            Physical::ByteArray => Self::Bytes(Arena::default()),
            _ => Self::Count(0),
        }
    }

    fn repeat(
        &mut self,
        from: &Values,
        (index, count): (usize, usize),
        budget: &mut Budget,
    ) -> Result<(), Error> {
        match (self, from) {
            (Self::Fixed { width, bytes }, Self::Fixed { bytes: source, .. }) => {
                let value = &source[index * *width..(index + 1) * *width];
                budget.stage(value.len().checked_mul(count))?;
                bytes.reserve(value.len() * count);
                // A width the compiler knows copies without a call.
                fn copies<const N: usize>(bytes: &mut Vec<u8>, value: &[u8], count: usize) {
                    let value: [u8; N] = value.try_into().expect("a value of its width");
                    for _ in 0..count {
                        bytes.extend_from_slice(&value);
                    }
                }
                match value.len() {
                    4 => copies::<4>(bytes, value, count),
                    8 => copies::<8>(bytes, value, count),
                    _ => {
                        for _ in 0..count {
                            bytes.extend_from_slice(value);
                        }
                    }
                }
            }
            (Self::Bytes(values), Self::Bytes(source)) => {
                values.repeat(source, (index, count), budget)?;
            }
            (Self::Count(total), _) => *total += count,
            _ => unreachable!("values of one physical type"),
        }
        Ok(())
    }

    fn append(&mut self, other: Values) {
        match (self, other) {
            (Self::Fixed { bytes, .. }, Self::Fixed { bytes: more, .. }) => {
                if bytes.is_empty() {
                    *bytes = more;
                } else {
                    bytes.extend_from_slice(&more);
                }
            }
            (Self::Bytes(values), Self::Bytes(more)) => values.append(more),
            (Self::Count(total), other) => *total += other.len(),
            _ => unreachable!("values of one physical type"),
        }
    }
}

/// 0 when it has no fixed width; a fixed-length type of a negative length,
/// which the footer refuses, has none.
fn width(leaf: &Leaf) -> usize {
    payload::width(leaf).ok().flatten().unwrap_or(0)
}

/// A column `keep` marks keeps its values; every column is read.
pub(super) fn read(
    file: &[u8],
    pages: &[Page],
    bodies: Option<&Bodies>,
    footer: &Footer,
    keep: &[bool],
    arrow: &arrow_schema::Schema,
    (groups, window): (std::ops::Range<usize>, Option<std::ops::Range<usize>>),
) -> Result<Vec<Column>, Error> {
    let leaves = &footer.schema.leaves;
    let shapes = shape::constraints(arrow, &footer.schema)?;
    if keep.len() != leaves.len() {
        return Err(Error::Malformed);
    }
    let mut result: Vec<_> = leaves.iter().map(|_| Column::Discard).collect();
    let first = groups.start;
    let row_groups = footer.row_groups.get(groups).ok_or(Error::Malformed)?;
    // Room for the records the window keeps, or the row groups declare, up
    // to [`RESERVED_RECORDS`]: a column of more grows as it reads them, so
    // a declared count no file holds reserves nothing past it. A count that
    // does not read is refused where it is read.
    let records = match &window {
        Some(window) => window.len(),
        None => row_groups
            .iter()
            .filter_map(|group| usize::try_from(group.num_rows).ok())
            .fold(0usize, usize::saturating_add),
    }
    .min(RESERVED_RECORDS);
    let mut before = 0usize;
    let mut windows = Vec::with_capacity(row_groups.len());
    for group in row_groups {
        let rows = usize::try_from(group.num_rows).map_err(|_| Error::Malformed)?;
        windows.push(match &window {
            Some(window) => {
                let start = window.start.saturating_sub(before).min(rows);
                start..window.end.saturating_sub(before).clamp(start, rows)
            }
            None => 0..rows,
        });
        before = before.saturating_add(rows);
    }
    // Every kept column's slots are held before any chunk is read.
    let mut budget = Budget::default();
    for kept in &windows {
        for (leaf, _) in leaves.iter().zip(keep).filter(|(_, keep)| **keep) {
            budget.hold(Budget::slots(leaf, kept.len()))?;
        }
    }
    for (offset, group) in row_groups.iter().enumerate() {
        let row_group = first + offset;
        let rows = usize::try_from(group.num_rows).map_err(|_| Error::Malformed)?;
        let kept = &windows[offset];
        for (index, leaf) in leaves.iter().enumerate() {
            let chunk = group.columns.get(index).ok_or(Error::Malformed)?;
            // The column reader makes a decompressor for the chunk's codec
            // before it reads a page, and has none for LZO.
            if chunk.codec == Codec::Lzo {
                return Err(Error::Malformed);
            }
            let levels = usize::try_from(chunk.num_values).map_err(|_| Error::Malformed)?;
            budget.admit_chunk(leaf, levels, keep[index])?;
            let at = (row_group, index);
            let start = pages.partition_point(|page| (page.row_group, page.column) < at);
            let end = pages.partition_point(|page| (page.row_group, page.column) <= at);
            let mut chunk = Chunk::new(file, (&pages[start..end], start), bodies, leaf, budget);
            let mut shapes = shapes[index].clone();
            let present = chunk.collect((rows, levels), &mut shapes, keep[index])?;
            // The chunk's values are released with it, and a kept column
            // holds the bytes it appends.
            budget = Budget {
                staged: 0,
                ..chunk.budget
            };
            if keep[index] {
                if matches!(result[index], Column::Discard) {
                    result[index] = Column::new(leaf, records)?;
                }
                let held = value_bytes(&result[index]);
                append(
                    &mut result[index],
                    &present,
                    chunk.values,
                    (records, kept.clone()),
                )?;
                budget.hold(Some(value_bytes(&result[index]) - held))?;
            }
        }
    }
    // A file of no rows may hold no row groups; its kept columns keep their
    // physical type.
    for (index, leaf) in leaves.iter().enumerate() {
        if keep[index] && matches!(result[index], Column::Discard) {
            result[index] = Column::new(leaf, 0)?;
        }
    }
    Ok(result)
}

fn value_bytes(column: &Column) -> usize {
    match column {
        Column::Bytes(binary) => binary.bytes(),
        _ => 0,
    }
}

fn append(
    column: &mut Column,
    present: &[bool],
    values: Values,
    (records, window): (usize, std::ops::Range<usize>),
) -> Result<(), Error> {
    let count = |slots: &[bool]| slots.iter().filter(|&&present| present).count();
    if count(present) != values.len() {
        return Err(Error::Malformed);
    }
    let window = window.start.min(present.len())..window.end.min(present.len());
    let skip = count(&present[..window.start]);
    let present = &present[window];
    let taken = skip..skip + count(present);
    match (column, values) {
        (Column::Int32(out), Values::Fixed { width: 4, bytes }) => {
            fixed_slots(
                out,
                present,
                &bytes[4 * taken.start..4 * taken.end],
                i32::from_le_bytes,
            );
        }
        (Column::Int64(out), Values::Fixed { width: 8, bytes }) => {
            fixed_slots(
                out,
                present,
                &bytes[8 * taken.start..8 * taken.end],
                i64::from_le_bytes,
            );
        }
        (Column::Float(out), Values::Fixed { width: 4, bytes }) => {
            fixed_slots(
                out,
                present,
                &bytes[4 * taken.start..4 * taken.end],
                f32::from_le_bytes,
            );
        }
        (Column::Double(out), Values::Fixed { width: 8, bytes }) => {
            fixed_slots(
                out,
                present,
                &bytes[8 * taken.start..8 * taken.end],
                f64::from_le_bytes,
            );
        }
        (Column::Bytes(out), Values::Bytes(arena)) => {
            let end_of = |value: Option<usize>| value.map_or(0, |value| arena.ends[value]);
            let from = end_of(taken.start.checked_sub(1));
            let to = end_of(taken.end.checked_sub(1)).max(from);
            let base = out.data.len();
            if base == 0 {
                // Room for `records` slots of the window's mean length,
                // within the offsets a column's text fits (`UTF8_OFFSETS`).
                let room = ((to - from) / present.len().max(1))
                    .saturating_mul(records)
                    .min(i32::MAX as usize);
                if from == 0 && to == arena.data.len() {
                    out.data = arena.data;
                } else {
                    out.data.extend_from_slice(&arena.data[from..to]);
                }
                out.data.reserve(room.saturating_sub(out.data.len()));
            } else {
                out.data.extend_from_slice(&arena.data[from..to]);
            }
            // Missing values hold no bytes, so each slot ends where the
            // last present value does.
            let mut end = *out.offsets.last().expect("an offset before each slot");
            let mut next = taken.start;
            out.offsets.extend(present.iter().map(|&present| {
                if present {
                    end = base + arena.ends[next] - from;
                    next += 1;
                }
                end
            }));
            out.validity.extend_from_slice(present);
        }
        _ => return Err(Error::Malformed),
    }
    Ok(())
}

fn fixed_slots<T: Copy + Default, const N: usize>(
    out: &mut Stored<T>,
    present: &[bool],
    bytes: &[u8],
    decode: fn([u8; N]) -> T,
) {
    let (mut payloads, mut validity) = std::mem::take(out).into_parts();
    let mut values = bytes
        .chunks_exact(N)
        .map(|value| decode(value.try_into().expect("a value of its width")));
    if values.len() == present.len() {
        payloads.extend(values);
    } else {
        payloads.reserve(present.len());
        for &present in present {
            payloads.push(match present {
                true => values.next().expect("a value per present slot"),
                false => T::default(),
            });
        }
    }
    validity.extend_from_slice(present);
    *out = Stored::from_parts(payloads, validity).expect("a payload per slot");
}

struct Loaded {
    levels: usize,
    repetition: Vec<i16>,
    definition: Vec<i16>,
    /// RLE booleans, which the reader decodes as it reads them, and how many
    /// the decoder was told the page holds.
    booleans: Option<(Rle<Box<[u8]>>, usize)>,
    /// Whether the page ends a record: it is the chunk's last.
    delimiter: bool,
    read: usize,
}

struct Chunk<'a> {
    file: &'a [u8],
    pages: &'a [Page],
    first: usize,
    bodies: Option<&'a Bodies>,
    leaf: &'a Leaf,
    next: usize,
    dictionary: Option<Values>,
    page: Option<Loaded>,
    values: Values,
    /// Whether a record is in progress (the reader's `has_partial`).
    partial: bool,
    budget: Budget,
}

impl<'a> Chunk<'a> {
    fn new(
        file: &'a [u8],
        (pages, first): (&'a [Page], usize),
        bodies: Option<&'a Bodies>,
        leaf: &'a Leaf,
        budget: Budget,
    ) -> Self {
        Self {
            file,
            pages,
            first,
            bodies,
            leaf,
            next: 0,
            dictionary: None,
            page: None,
            values: Values::empty(leaf),
            partial: false,
            budget,
        }
    }

    /// Read the chunk whole, as the old reader did: reads of [`BATCH`]
    /// records until one reads nothing.
    fn collect(
        &mut self,
        (rows, levels): (usize, usize),
        shapes: &mut [shape::List],
        keep: bool,
    ) -> Result<Vec<bool>, Error> {
        let mut present = Vec::with_capacity(if keep { rows.min(levels) } else { 0 });
        let (mut seen_rows, mut seen_levels) = (0usize, 0usize);
        let (mut definitions, mut repetitions) = (Vec::new(), Vec::new());
        loop {
            definitions.clear();
            repetitions.clear();
            let (records, count) = self.read_records(&mut definitions, &mut repetitions)?;
            if records == 0 && count == 0 {
                break;
            }
            seen_rows = seen_rows
                .checked_add(records)
                .filter(|seen| *seen <= rows)
                .ok_or(Error::Malformed)?;
            seen_levels = seen_levels
                .checked_add(count)
                .filter(|seen| *seen <= levels)
                .ok_or(Error::Malformed)?;
            if !shapes.is_empty() {
                for index in 0..count {
                    let definition = definitions.get(index).copied().unwrap_or(0);
                    let repetition = repetitions.get(index).copied().unwrap_or(0);
                    for shape in shapes.iter_mut() {
                        shape.observe(definition, repetition)?;
                    }
                }
            }
            if keep {
                // A level beyond the definitions read, of a column without
                // them, is of definition zero.
                let maximum = self.leaf.max_definition;
                let read = definitions.len().min(count);
                present.extend(definitions[..read].iter().map(|&level| level == maximum));
                present.extend(std::iter::repeat_n(maximum == 0, count - read));
            }
        }
        if seen_rows != rows || seen_levels != levels {
            return Err(Error::Malformed);
        }
        for shape in shapes {
            shape.finish()?;
        }
        Ok(present)
    }

    fn read_records(
        &mut self,
        definitions: &mut Vec<i16>,
        repetitions: &mut Vec<i16>,
    ) -> Result<(usize, usize), Error> {
        let (mut records, mut levels) = (0usize, 0usize);
        while records < BATCH && self.has_next()? {
            let leaf = self.leaf;
            let page = self.page.as_mut().expect("a loaded page");
            let remaining_records = BATCH - records;
            let remaining_levels = page.levels - page.read;
            let (records_read, to_read) = if leaf.max_repetition > 0 {
                let (mut ended, mut read) = (0, 0);
                for &level in &page.repetition[page.read..page.levels] {
                    // A level of zero begins a record, and so ends the one in
                    // progress. The level that completes the read stays
                    // unread and begins the next.
                    if level == 0 && self.partial {
                        ended += 1;
                        if ended == remaining_records {
                            self.partial = false;
                            break;
                        }
                    }
                    self.partial = true;
                    read += 1;
                }
                if read == remaining_levels && page.delimiter {
                    ended += usize::from(std::mem::take(&mut self.partial));
                }
                (ended, read)
            } else {
                let read = remaining_records.min(remaining_levels);
                (read, read)
            };
            let range = page.read..page.read + to_read;
            if leaf.max_definition > 0 {
                definitions.extend_from_slice(&page.definition[range.clone()]);
            }
            if leaf.max_repetition > 0 {
                repetitions.extend_from_slice(&page.repetition[range.clone()]);
            }
            if let Some((decoder, left)) = &mut page.booleans {
                let wanted = if leaf.max_definition > 0 {
                    page.definition[range]
                        .iter()
                        .filter(|&&level| level == leaf.max_definition)
                        .count()
                } else {
                    to_read
                };
                let read = decoder.get(wanted.min(*left))?;
                if read != wanted {
                    return Err(Error::Malformed);
                }
                *left -= read;
            }
            page.read += to_read;
            records += records_read;
            levels += to_read;
        }
        Ok((records, levels))
    }

    fn has_next(&mut self) -> Result<bool, Error> {
        match &self.page {
            Some(page) if page.levels != 0 && page.read != page.levels => Ok(true),
            _ => Ok(self.load()? && self.page.as_ref().is_some_and(|page| page.levels != 0)),
        }
    }

    fn load(&mut self) -> Result<bool, Error> {
        while let Some(page) = self.pages.get(self.next) {
            self.next += 1;
            match page.payload {
                Payload::Index => {}
                Payload::Dictionary { encoding, values } => {
                    self.configure_dictionary(self.next - 1, encoding, values)?;
                }
                Payload::DataV1 { .. } | Payload::DataV2 { .. } => {
                    self.page = Some(self.data_page(self.next - 1)?);
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn body(&self, index: usize) -> Result<std::borrow::Cow<'a, [u8]>, Error> {
        let kept = self
            .bodies
            .and_then(|bodies| bodies.get(self.first + index));
        Ok(match kept {
            Some(body) => std::borrow::Cow::Borrowed(body),
            None => std::borrow::Cow::Owned(compression::decode(&self.pages[index], self.file)?),
        })
    }

    fn configure_dictionary(&mut self, index: usize, code: i64, count: usize) -> Result<(), Error> {
        let encoding = closed_profile::encoding(code).ok_or(Error::Malformed)?;
        if !closed_profile::dictionary_page(encoding) || self.dictionary.is_some() {
            return Err(Error::Malformed);
        }
        let decoded = self.body(index)?;
        self.dictionary = Some(plain(&decoded, count, self.leaf)?);
        Ok(())
    }

    fn data_page(&mut self, index: usize) -> Result<Loaded, Error> {
        let (leaf, pages) = (self.leaf, self.pages);
        let page = &pages[index];
        check_header(self.file, page, leaf)?;
        let decoded = self.body(index)?;
        let data = payload::data(page, &decoded, leaf)?.ok_or(Error::Malformed)?;
        let encoding = closed_profile::encoding(data.encoding).ok_or(Error::Malformed)?;
        let delimiter = leaf.max_repetition > 0 && self.at_record_boundary()?;
        let repetition = levels(data.repetition, leaf.max_repetition, data.levels, true)?;
        let definition = levels(data.definition, leaf.max_definition, data.levels, false)?;
        let present = if leaf.max_definition > 0 {
            definition
                .iter()
                .filter(|&&level| level == leaf.max_definition)
                .count()
        } else {
            data.levels
        };
        // The decoder is told how many values the page holds: its levels on
        // a version 1 page, and its present values on a version 2 page.
        let told = match page.payload {
            Payload::DataV2 { values, nulls, .. } => values - nulls,
            _ => data.levels,
        };
        let decoder = Decoder::new(encoding, data.body, leaf, self.dictionary.is_some())?;
        let mut booleans = None;
        match decoder {
            Decoder::Rle(runs) => {
                // The decoder keeps its own copy of the runs, which it reads
                // as the page is read. No kept column holds booleans.
                let runs: Box<[u8]> = data.body[runs].into();
                booleans = Some((Rle::new(runs, 1)?, told));
                self.values.append(Values::Count(present));
            }
            // The reader reads values only from a page that has levels.
            decoder if data.levels > 0 => {
                let dictionary = self.dictionary.as_ref();
                let values = (&mut self.values, &mut self.budget);
                decoder.values(values, data.body, present, leaf, dictionary)?;
            }
            _ => {}
        }
        Ok(Loaded {
            levels: data.levels,
            repetition,
            definition,
            booleans,
            delimiter,
            read: 0,
        })
    }

    /// Whether the loaded page is the chunk's last, as the column reader
    /// tells by reading the next page header. It reads past an index page's
    /// header to the bytes after it, so it reads an index page's body, if it
    /// has one, as a page header.
    fn at_record_boundary(&self) -> Result<bool, Error> {
        for page in &self.pages[self.next..] {
            match page.payload {
                Payload::Index if !page.body.is_empty() => return Err(Error::Malformed),
                Payload::Index => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
}

/// The level encodings of a version 1 page are codes the format knows, even
/// for levels the column does not have.
fn check_header(file: &[u8], page: &Page, leaf: &Leaf) -> Result<(), Error> {
    let (header, _) = compact::parse(&file[page.header.clone()])?;
    let detail = match page.payload {
        Payload::DataV1 {
            definition_encoding,
            repetition_encoding,
            ..
        } => {
            for code in [definition_encoding, repetition_encoding] {
                closed_profile::encoding(code).ok_or(Error::Malformed)?;
            }
            header.field(5)?
        }
        _ => {
            let detail = header.field(8)?;
            let rows = detail.map(|detail| detail.field(3)).transpose()?.flatten();
            if !matches!(rows, Some(Value::Integer(rows)) if rows >= 0) {
                return Err(Error::Malformed);
            }
            detail
        }
    };
    let detail = detail.ok_or(Error::Malformed)?;
    let id = if matches!(page.payload, Payload::DataV1 { .. }) {
        5
    } else {
        8
    };
    if let Some(statistics) = detail.field(id)? {
        super::footer::statistics(statistics, leaf.physical)?;
    }
    Ok(())
}

/// The repetition levels' decoder, `ahead`, reads [`LEVELS`] levels at a
/// time until it has read the page's.
fn levels(
    (bytes, encoding): (&[u8], i64),
    maximum: i16,
    count: usize,
    ahead: bool,
) -> Result<Vec<i16>, Error> {
    if maximum == 0 {
        return Ok(Vec::new());
    }
    let width = 16 - (maximum as u16).leading_zeros();
    if closed_profile::encoding(encoding) == Some(Encoding::Rle) {
        let mut decoder = Rle::new(bytes, width)?;
        if ahead {
            let mut read = 0;
            while read < count {
                match decoder.get(LEVELS)? {
                    0 => return Err(Error::Malformed),
                    more => read += more,
                }
            }
        }
    }
    let mut levels = Vec::with_capacity(count);
    payload::level_runs(bytes, maximum, encoding, count, |value, run| {
        levels.extend(std::iter::repeat_n(value as i16, run));
        Ok(())
    })?;
    Ok(levels)
}

/// The column reader's RLE decoder, counting the values it reads.
struct Rle<B> {
    bytes: B,
    byte: usize,
    bit: usize,
    width: u32,
    repeated: usize,
    packed: usize,
}

impl<B: AsRef<[u8]>> Rle<B> {
    /// Given its bytes, the decoder reads its first run.
    fn new(bytes: B, width: u32) -> Result<Self, Error> {
        let mut decoder = Self {
            bytes,
            byte: 0,
            bit: 0,
            width,
            repeated: 0,
            packed: 0,
        };
        decoder.reload()?;
        Ok(decoder)
    }

    fn aligned(&mut self, count: usize) -> bool {
        self.byte += self.bit.div_ceil(8);
        self.bit = 0;
        let end = self.byte.saturating_add(count);
        if end > self.bytes.as_ref().len() {
            return false;
        }
        self.byte = end;
        true
    }

    fn vlq(&mut self) -> Result<Option<i64>, Error> {
        let mut value = 0i64;
        for index in 0..=10 {
            if !self.aligned(1) {
                return Ok(None);
            }
            if index == 10 {
                return Err(Error::Malformed);
            }
            let byte = self.bytes.as_ref()[self.byte - 1];
            value |= i64::from(byte & 0x7f) << (7 * index);
            if byte & 0x80 == 0 {
                return Ok(Some(value));
            }
        }
        unreachable!("the loop returns")
    }

    /// A header of zero ends the runs of one read.
    fn reload(&mut self) -> Result<bool, Error> {
        match self.vlq()? {
            None | Some(0) => Ok(false),
            Some(indicator) if indicator & 1 == 1 => {
                self.packed = (indicator >> 1).wrapping_mul(8) as u32 as usize;
                Ok(true)
            }
            Some(indicator) => {
                self.repeated = (indicator >> 1) as u32 as usize;
                if !self.aligned(self.width.div_ceil(8) as usize) {
                    return Err(Error::Malformed);
                }
                Ok(true)
            }
        }
    }

    fn get(&mut self, count: usize) -> Result<usize, Error> {
        let mut read = 0;
        while read < count {
            if self.repeated > 0 {
                let run = self.repeated.min(count - read);
                self.repeated -= run;
                read += run;
            } else if self.packed > 0 {
                // As many of the bit-packed values as its bits hold.
                let width = self.width as usize;
                let left = (self.bytes.as_ref().len() - self.byte) * 8 - self.bit;
                let wanted = self.packed.min(count - read);
                let run = left
                    .checked_div(width)
                    .map_or(wanted, |most| wanted.min(most));
                if run == 0 {
                    self.packed = 0;
                    continue;
                }
                let bits = self.bit + run * width;
                self.byte += bits / 8;
                self.bit = bits % 8;
                self.packed -= run;
                read += run;
            } else if !self.reload()? {
                break;
            }
        }
        Ok(read)
    }
}

/// RLE booleans lie in the range it holds of the page's value bytes.
enum Decoder {
    Plain,
    Rle(std::ops::Range<usize>),
    Delta(Encoding),
    Split,
    Dictionary,
}

impl Decoder {
    fn new(encoding: Encoding, body: &[u8], leaf: &Leaf, dictionary: bool) -> Result<Self, Error> {
        if closed_profile::dictionary_data(encoding) {
            let (&width, indices) = body.split_first().ok_or(Error::Malformed)?;
            if !dictionary {
                return Err(Error::Malformed);
            }
            Rle::new(indices, u32::from(width))?;
            return Ok(Self::Dictionary);
        }
        if !closed_profile::decodes(leaf.physical, encoding) {
            return Err(Error::Malformed);
        }
        Ok(match encoding {
            Encoding::Plain => Self::Plain,
            Encoding::Rle => {
                let size = body.get(..4).ok_or(Error::Malformed)?;
                let size = i32::from_le_bytes(size.try_into().unwrap()) as usize;
                if body.len() - 4 < size {
                    return Err(Error::Malformed);
                }
                Self::Rle(4..4 + size)
            }
            Encoding::ByteStreamSplit => Self::Split,
            encoding => Self::Delta(encoding),
        })
    }

    fn values(
        self,
        (values, budget): (&mut Values, &mut Budget),
        body: &[u8],
        present: usize,
        leaf: &Leaf,
        dictionary: Option<&Values>,
    ) -> Result<(), Error> {
        match self {
            Self::Plain => values.append(plain(body, present, leaf)?),
            Self::Split => values.append(split(body, present, leaf)?),
            Self::Delta(encoding) => {
                values.append(delta_values(body, encoding, (present, budget), leaf)?);
            }
            Self::Dictionary => {
                let dictionary = dictionary.ok_or(Error::Malformed)?;
                let entries = dictionary.len();
                let mut taken = 0;
                // A refusal of the budget, which the runs' visit cannot carry.
                let mut refused = None;
                let runs = rle::hybrid(&body[1..], u32::from(body[0]), present, |index, run| {
                    if index as usize >= entries {
                        return Err(compact::Error::Malformed);
                    }
                    if let Err(error) = values.repeat(dictionary, (index as usize, run), budget) {
                        refused = Some(error);
                        return Err(compact::Error::Malformed);
                    }
                    taken += run;
                    Ok(())
                });
                if let Some(error) = refused {
                    return Err(error);
                }
                runs?;
                if taken != present {
                    return Err(Error::Malformed);
                }
            }
            Self::Rle(..) => unreachable!("RLE booleans decode as they are read"),
        }
        Ok(())
    }
}

/// A fixed-length type of no length has none to read.
fn plain(body: &[u8], count: usize, leaf: &Leaf) -> Result<Values, Error> {
    match leaf.physical {
        Physical::Boolean => {
            if count.div_ceil(8) > body.len() {
                return Err(Error::Malformed);
            }
            Ok(Values::Count(count))
        }
        Physical::ByteArray => {
            let mut values = Arena::default();
            let mut rest = body;
            for _ in 0..count {
                let header = rest.get(..4).ok_or(Error::Malformed)?;
                let length = u32::from_le_bytes(header.try_into().unwrap()) as usize;
                let end = length.checked_add(4).ok_or(Error::Malformed)?;
                values.push(rest.get(4..end).ok_or(Error::Malformed)?);
                rest = &rest[end..];
            }
            Ok(Values::Bytes(values))
        }
        _ => {
            let width = width(leaf);
            if width == 0 {
                return Err(Error::Malformed);
            }
            let size = count.checked_mul(width).ok_or(Error::Malformed)?;
            let bytes = body.get(..size).ok_or(Error::Malformed)?;
            Ok(fixed(leaf, width, bytes.to_vec()))
        }
    }
}

fn fixed(leaf: &Leaf, width: usize, bytes: Vec<u8>) -> Values {
    match leaf.physical {
        Physical::Int32 | Physical::Int64 | Physical::Float | Physical::Double => {
            Values::Fixed { width, bytes }
        }
        _ => Values::Count(bytes.len() / width),
    }
}

/// `count` byte stream split values from `body`, which holds whole values
/// and at least `count` of them (`payload::split`): byte `j` of value `k` is
/// byte `k + j * stride` of the page, the stride being the values it holds.
fn split(body: &[u8], count: usize, leaf: &Leaf) -> Result<Values, Error> {
    payload::split(body, count, leaf)?;
    let width = width(leaf);
    let stride = body.len() / width;
    let mut bytes = Vec::with_capacity(count * width);
    for value in 0..count {
        bytes.extend((0..width).map(|byte| body[value + byte * stride]));
    }
    Ok(fixed(leaf, width, bytes))
}

/// `count` delta-encoded values from `body`, which admission has checked
/// against that count (`delta::admit`); the prefixes a delta byte array's
/// values share, which can grow them far past the page, are staged in
/// `budget` before they are copied.
fn delta_values(
    body: &[u8],
    encoding: Encoding,
    (count, budget): (usize, &mut Budget),
    leaf: &Leaf,
) -> Result<Values, Error> {
    let lengths = |bytes: &[u8]| -> Result<(usize, Vec<usize>), Error> {
        let mut lengths = Vec::new();
        let (offset, _) = delta::scan(bytes, 32, count, |length| {
            lengths.push(usize::try_from(length).map_err(|_| compact::Error::Malformed)?);
            Ok(())
        })?;
        Ok((offset, lengths))
    };
    match encoding {
        Encoding::DeltaBinaryPacked => {
            let width = width(leaf);
            let mut bytes = Vec::with_capacity(count * width);
            delta::scan(body, 8 * width as u32, count, |value| {
                bytes.extend_from_slice(&value.to_le_bytes()[..width]);
                Ok(())
            })?;
            Ok(fixed(leaf, width, bytes))
        }
        Encoding::DeltaLengthByteArray => {
            let (mut at, lengths) = lengths(body)?;
            let mut values = Arena::default();
            for length in lengths.into_iter().take(count) {
                let end = at.checked_add(length).ok_or(Error::Malformed)?;
                values.push(body.get(at..end).ok_or(Error::Malformed)?);
                at = end;
            }
            Ok(Values::Bytes(values))
        }
        _ => {
            let (offset, prefixes) = lengths(body)?;
            let rest = &body[offset..];
            let (mut at, suffixes) = lengths(rest)?;
            let mut previous: Vec<u8> = Vec::new();
            let mut values = Arena::default();
            for (prefix, suffix) in prefixes.into_iter().zip(suffixes).take(count) {
                let end = at.checked_add(suffix).ok_or(Error::Malformed)?;
                let shared = previous.get(..prefix).ok_or(Error::Malformed)?;
                budget.stage(Some(prefix))?;
                let mut value = shared.to_vec();
                value.extend_from_slice(rest.get(at..end).ok_or(Error::Malformed)?);
                at = end;
                values.push(&value);
                previous = value;
            }
            if leaf.physical == Physical::ByteArray {
                Ok(Values::Bytes(values))
            } else {
                Ok(Values::Count(values.len()))
            }
        }
    }
}
