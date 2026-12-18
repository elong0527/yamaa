//! Stable, exact partitioning of an immutable normalized table snapshot.

use crate::{
    table::{CellError, ColumnRef, TableAccess, ValueRef},
    temporal::{Date, DateTime, Time},
};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, TryReserveError};
use std::hash::{BuildHasher, BuildHasherDefault, Hash, Hasher};

/// Finite float bits suffice for equality after canonicalizing signed zero. Under
/// grouping equality (`From`) types remain distinct; normalized table columns
/// have one declared logical type.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key<'a> {
    Missing,
    Str(&'a str),
    Int(i64),
    Float(u64),
    Bool(bool),
    Date(Date),
    DateTime(DateTime),
    Time(Time),
}

/// Temporal values hash their civil fields, as their equality compares only
/// those. Always inlined: a grouping hashes every key of every row, and an
/// out-of-line call writes each key to memory first.
impl std::hash::Hash for Key<'_> {
    #[inline(always)]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Missing => (),
            Self::Str(value) => value.hash(state),
            Self::Int(value) => value.hash(state),
            Self::Float(bits) => bits.hash(state),
            Self::Bool(value) => value.hash(state),
            Self::Date(value) => value.fields().hash(state),
            Self::DateTime(value) => value.fields().hash(state),
            Self::Time(value) => value.hash(state),
        }
    }
}

impl<'a> From<ValueRef<'a>> for Key<'a> {
    fn from(value: ValueRef<'a>) -> Self {
        match value {
            ValueRef::Missing => Self::Missing,
            ValueRef::Str(value) => Self::Str(value),
            ValueRef::Int(value) => Self::Int(value),
            ValueRef::Float(value) => Self::Float(if value.get() == 0.0 {
                0
            } else {
                value.get().to_bits()
            }),
            ValueRef::Bool(value) => Self::Bool(value),
            ValueRef::Date(value) => Self::Date(value),
            ValueRef::DateTime(value) => Self::DateTime(value),
            ValueRef::Time(value) => Self::Time(value),
        }
    }
}

impl<'a> Key<'a> {
    pub(crate) fn hasher() -> ahash::RandomState {
        ahash::RandomState::with_seeds(SEEDS[0], SEEDS[1], SEEDS[2], SEEDS[3])
    }

    /// `value` under key equality (VALUE-19, LOOKUP-9): an integral float
    /// within the `int` range is the `Int` it equals, and every other value
    /// as grouping equality has it.
    pub(crate) fn matching(value: ValueRef<'a>) -> Self {
        if let ValueRef::Float(number) = value {
            let number = number.get();
            if number == number.trunc()
                && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&number)
            {
                return Self::Int(number as i64);
            }
        }
        Self::from(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum OwnedKey {
    Missing,
    Str(Box<str>),
    Int(i64),
    Float(u64),
    Bool(bool),
    Date(Date),
    DateTime(DateTime),
    Time(Time),
}

impl From<Key<'_>> for OwnedKey {
    fn from(key: Key<'_>) -> Self {
        match key {
            Key::Missing => Self::Missing,
            Key::Str(value) => Self::Str(value.into()),
            Key::Int(value) => Self::Int(value),
            Key::Float(bits) => Self::Float(bits),
            Key::Bool(value) => Self::Bool(value),
            Key::Date(value) => Self::Date(value),
            Key::DateTime(value) => Self::DateTime(value),
            Key::Time(value) => Self::Time(value),
        }
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum GroupingError<E> {
    #[error("table grouping empty columns")]
    EmptyColumns,
    #[error("table grouping invalid column: position={position:?}, column={column:?}")]
    InvalidColumn { position: usize, column: usize },
    #[error("table grouping duplicate column: position={position:?}, column={column:?}")]
    DuplicateColumn { position: usize, column: usize },
    #[error("table grouping allocation")]
    Allocation,
    #[error("table grouping cell: row={row:?}, column={column:?}, error={error:?}")]
    Cell {
        row: usize,
        column: usize,
        error: CellError<E>,
    },
}

/// Partition all rows by bound columns (ROW-4). Each member list is strictly
/// increasing for ordered folds.
pub fn partition<T: TableAccess + ?Sized>(
    table: &T,
    columns: &[usize],
) -> Result<Vec<Vec<usize>>, GroupingError<T::Error>> {
    partition_by(table, columns, Key::from)
}

/// Partition all rows as [`partition`] does, comparing each value under key
/// equality ([`Key::matching`]); missing values still compare equal (LOOKUP-17).
pub(crate) fn partition_matching<T: TableAccess + ?Sized>(
    table: &T,
    columns: &[usize],
) -> Result<Vec<Vec<usize>>, GroupingError<T::Error>> {
    partition_by(table, columns, Key::matching)
}

fn partition_by<'t, T: TableAccess + ?Sized>(
    table: &'t T,
    columns: &[usize],
    key_of: fn(ValueRef<'t>) -> Key<'t>,
) -> Result<Vec<Vec<usize>>, GroupingError<T::Error>> {
    if columns.is_empty() {
        return Err(GroupingError::EmptyColumns);
    }
    for (position, &column) in columns.iter().enumerate() {
        if column >= table.schema().columns().len() {
            return Err(GroupingError::InvalidColumn { position, column });
        }
        if columns[..position].contains(&column) {
            return Err(GroupingError::DuplicateColumn { position, column });
        }
    }
    let rows = table.row_count();
    // Each cell is read in row order, so the first unreadable cell fails the
    // partition before any grouping.
    let width = columns.len();
    let mut keys = Vec::new();
    keys.try_reserve_exact(rows.saturating_mul(width))
        .map_err(|_| GroupingError::Allocation)?;
    for row in 0..rows {
        for &column in columns {
            keys.push(key_of(
                table
                    .cell(row, column)
                    .map_err(|error| GroupingError::Cell { row, column, error })?,
            ));
        }
    }
    let groups = partition_keys(rows, width, |row, position| {
        keys[row * width + position].clone()
    })
    .map_err(|_| GroupingError::Allocation)?;
    Ok(groups.into_vecs())
}

const SEEDS: [u64; 4] = [
    0x243f_6a88_85a3_08d3,
    0x1319_8a2e_0370_7344,
    0xa409_3822_299f_31d0,
    0x082e_fa98_ec4e_6c89,
];

/// The map's key is already a well-mixed hash, so it passes through.
#[derive(Default)]
struct Prehashed(u64);

impl Hasher for Prehashed {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("the map's key is a row hash")
    }

    fn write_u64(&mut self, hash: u64) {
        self.0 = hash;
    }
}

pub(crate) struct Groups {
    offsets: Vec<usize>,
    members: Vec<usize>,
}

impl Groups {
    pub(crate) fn len(&self) -> usize {
        self.offsets.len() - 1
    }

    pub(crate) fn group(&self, group: usize) -> &[usize] {
        &self.members[self.offsets[group]..self.offsets[group + 1]]
    }

    pub(crate) fn from_assignment(
        group_of: &[usize],
        groups: usize,
    ) -> Result<Self, TryReserveError> {
        let mut offsets = Vec::new();
        offsets.try_reserve_exact(groups + 1)?;
        // Groups that are runs of consecutive items, numbered in item order,
        // hold the items in order.
        if group_of.first().is_none_or(|&group| group == 0)
            && group_of.last().map_or(0, |&group| group + 1) == groups
            && group_of
                .windows(2)
                .all(|pair| pair[1] == pair[0] || pair[1] == pair[0] + 1)
        {
            let mut members = Vec::new();
            members.try_reserve_exact(group_of.len())?;
            members.extend(0..group_of.len());
            offsets.extend(
                (0..group_of.len())
                    .filter(|&item| item == 0 || group_of[item] != group_of[item - 1]),
            );
            offsets.push(group_of.len());
            return Ok(Self { offsets, members });
        }
        offsets.resize(groups + 1, 0usize);
        for (group, items) in group_runs(group_of) {
            offsets[group + 1] += items.len();
        }
        for group in 0..groups {
            offsets[group + 1] += offsets[group];
        }
        let mut cursor = Vec::new();
        cursor.try_reserve_exact(groups + 1)?;
        cursor.extend_from_slice(&offsets);
        let mut members = Vec::new();
        members.try_reserve_exact(group_of.len())?;
        members.resize(group_of.len(), 0usize);
        for (group, items) in group_runs(group_of) {
            let at = cursor[group];
            cursor[group] += items.len();
            for (member, item) in members[at..at + items.len()].iter_mut().zip(items) {
                *member = item;
            }
        }
        Ok(Self { offsets, members })
    }

    pub(crate) fn whole(count: usize) -> Self {
        Self {
            offsets: vec![0, count],
            members: (0..count).collect(),
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &[usize]> + '_ {
        (0..self.len()).map(|group| self.group(group))
    }

    pub(crate) fn into_vecs(self) -> Vec<Vec<usize>> {
        (0..self.len())
            .map(|group| self.group(group).to_vec())
            .collect()
    }
}

fn group_runs(group_of: &[usize]) -> impl Iterator<Item = (usize, std::ops::Range<usize>)> + '_ {
    let mut start = 0;
    std::iter::from_fn(move || {
        let group = *group_of.get(start)?;
        let end = group_of[start..]
            .iter()
            .position(|&other| other != group)
            .map_or(group_of.len(), |length| start + length);
        let run = (group, start..end);
        start = end;
        Some(run)
    })
}

/// Partition items `0..count`; `key(item, position)` is the item's key at a
/// key position, for `width` positions. Groups follow first occurrence and
/// members item order; no output depends on the path or on the hasher.
pub(crate) fn partition_keys<'v>(
    count: usize,
    width: usize,
    key: impl Fn(usize, usize) -> Key<'v>,
) -> Result<Groups, TryReserveError> {
    let (group_of, groups) = assign_keys(count, width, key)?;
    Groups::from_assignment(&group_of, groups)
}

/// [`Key`]'s order agrees with its equality, so while no key is less than the
/// one before, each run of equal keys is a group of its own and no hash table
/// is built. At the first key less than the one before, the groups found so
/// far seed a hash table and the remaining items hash.
pub(crate) fn assign_keys<'v>(
    count: usize,
    width: usize,
    key: impl Fn(usize, usize) -> Key<'v>,
) -> Result<(Vec<usize>, usize), TryReserveError> {
    let mut group_of = Vec::new();
    group_of.try_reserve_exact(count)?;
    let runs = ascending(count, width, &key, &mut group_of)?;
    let start = group_of.len();
    if start == count {
        return Ok((group_of, runs));
    }
    let mut hashed = Hashed::new(count, width, &key)?;
    // Each run takes its own number again: no two runs are equal.
    for item in 0..start {
        if item == 0 || group_of[item] != group_of[item - 1] {
            hashed.group(item);
        }
    }
    for item in start..count {
        group_of.push(hashed.group(item));
    }
    Ok((group_of, hashed.representative.len()))
}

fn ascending<'v>(
    count: usize,
    width: usize,
    key: &impl Fn(usize, usize) -> Key<'v>,
    group_of: &mut Vec<usize>,
) -> Result<usize, TryReserveError> {
    if count == 0 {
        return Ok(0);
    }
    let mut previous = Vec::new();
    previous.try_reserve_exact(width)?;
    previous.extend((0..width).map(|position| key(0, position)));
    group_of.push(0);
    let mut runs = 1;
    for item in 1..count {
        let mut order = std::cmp::Ordering::Equal;
        for (position, kept) in previous.iter_mut().enumerate() {
            let current = key(item, position);
            if order.is_eq() {
                order = current.cmp(kept);
                if order.is_lt() {
                    return Ok(runs);
                }
            }
            *kept = current;
        }
        if order.is_gt() {
            runs += 1;
        }
        group_of.push(runs - 1);
    }
    Ok(runs)
}

/// The groups [`assign_keys`] forms, read a column at a time, so each column's
/// storage is read in one pass (#4211). None at the first row whose key is
/// less than the one before it. Every row must lie within every column.
pub(crate) fn ascending_columns(
    columns: &[ColumnRef<'_>],
    rows: std::ops::Range<usize>,
) -> Result<Option<(Vec<usize>, usize)>, TryReserveError> {
    let count = rows.len();
    if count == 0 {
        return Ok(Some((Vec::new(), 0)));
    }
    let mut equal = Vec::new();
    equal.try_reserve_exact(count)?;
    equal.resize(count, true);
    equal[0] = false;
    for column in columns {
        let mut previous = Key::from(column.get(rows.start));
        for (index, row) in rows.clone().enumerate().skip(1) {
            let current = Key::from(column.get(row));
            if equal[index] {
                match current.cmp(&previous) {
                    std::cmp::Ordering::Less => return Ok(None),
                    std::cmp::Ordering::Greater => equal[index] = false,
                    std::cmp::Ordering::Equal => {}
                }
            }
            previous = current;
        }
    }
    let mut group_of = Vec::new();
    group_of.try_reserve_exact(count)?;
    let mut groups = 0;
    for same in equal {
        groups += usize::from(!same);
        group_of.push(groups - 1);
    }
    Ok(Some((group_of, groups)))
}

/// The hash only finds an item's candidate groups; equality decides, so no
/// output depends on the hasher. It is aHash under fixed seeds rather than
/// `std`'s SipHash: no key comes from an adversary the engine must resist,
/// and grouping is on every run's path.
struct Hashed<'k, K> {
    first: HashMap<u64, usize, BuildHasherDefault<Prehashed>>,
    state: ahash::RandomState,
    chain: Vec<usize>,
    representative: Vec<usize>,
    width: usize,
    /// Borrowed, so a key is the closure's own call, which inlines.
    key: &'k K,
}

impl<'k, 'v, K: Fn(usize, usize) -> Key<'v>> Hashed<'k, K> {
    fn new(count: usize, width: usize, key: &'k K) -> Result<Self, TryReserveError> {
        let mut first: HashMap<u64, usize, BuildHasherDefault<Prehashed>> = HashMap::default();
        first.try_reserve(count)?;
        Ok(Self {
            first,
            state: ahash::RandomState::with_seeds(SEEDS[0], SEEDS[1], SEEDS[2], SEEDS[3]),
            chain: Vec::new(),
            representative: Vec::new(),
            width,
            key,
        })
    }

    fn group(&mut self, item: usize) -> usize {
        let (key, width) = (self.key, self.width);
        let mut hasher = self.state.build_hasher();
        for position in 0..width {
            key(item, position).hash(&mut hasher);
        }
        let hash = hasher.finish();
        let equal = |left: usize, right: usize| {
            (0..width).all(|position| key(left, position) == key(right, position))
        };
        match self.first.entry(hash) {
            Entry::Vacant(entry) => {
                let group = self.representative.len();
                entry.insert(group);
                self.representative.push(item);
                self.chain.push(usize::MAX);
                group
            }
            Entry::Occupied(entry) => {
                let mut group = *entry.get();
                loop {
                    if equal(self.representative[group], item) {
                        break group;
                    }
                    if self.chain[group] == usize::MAX {
                        let created = self.representative.len();
                        self.representative.push(item);
                        self.chain.push(usize::MAX);
                        self.chain[group] = created;
                        break created;
                    }
                    group = self.chain[group];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // The seam is the crate-private grouping core (#4211): items in key
    // order group as runs without hashing, items out of order hash, and
    // either way the groups are ROW-4's, written here by hand: members in
    // item order (#4209), a missing value a key of its own, the float zero
    // signs and a date's precision ignored.
    use super::*;
    use crate::table::ColumnValues;
    use crate::temporal::Precision;
    use crate::value::FiniteFloat;

    fn groups(keys: &[ValueRef<'_>]) -> (Vec<usize>, usize) {
        assign_keys(keys.len(), 1, |item, _| Key::from(keys[item])).unwrap()
    }

    #[test]
    fn items_group_as_runs_in_key_order_and_by_first_occurrence_out_of_it() {
        let zero = |value: f64| ValueRef::Float(FiniteFloat::new(value).unwrap());
        let day = |precision| ValueRef::Date(Date::new(2024, 2, 29, precision).unwrap());
        let cases = [
            (
                "in key order, missing first",
                vec![
                    ValueRef::Missing,
                    ValueRef::Missing,
                    ValueRef::Int(1),
                    ValueRef::Int(1),
                    ValueRef::Int(2),
                ],
                (vec![0, 0, 1, 1, 2], 3),
            ),
            (
                "in key order, equal under grouping equality",
                vec![zero(-0.0), zero(0.0), zero(1.5)],
                (vec![0, 0, 1], 2),
            ),
            (
                "a date's precision ignored",
                vec![day(Precision::Year), day(Precision::Day)],
                (vec![0, 0], 1),
            ),
            (
                "in key order, then a decrease",
                vec![
                    ValueRef::Int(1),
                    ValueRef::Int(2),
                    ValueRef::Int(2),
                    ValueRef::Int(3),
                    ValueRef::Int(1),
                    ValueRef::Int(3),
                    ValueRef::Int(4),
                ],
                (vec![0, 1, 1, 2, 0, 2, 3], 4),
            ),
        ];
        for (label, keys, expected) in cases {
            assert_eq!(groups(&keys), expected, "{label}");
        }
    }

    #[test]
    fn group_members_follow_item_order_whether_groups_are_runs_or_interleave() {
        // A label, each item's group, how many groups, and their members.
        type Case = (&'static str, &'static [usize], usize, Vec<Vec<usize>>);
        let cases: [Case; 4] = [
            (
                "runs numbered in item order",
                &[0, 0, 1, 2, 2],
                3,
                vec![vec![0, 1], vec![2], vec![3, 4]],
            ),
            (
                "runs of groups that recur",
                &[0, 0, 1, 1, 0, 0, 2],
                3,
                vec![vec![0, 1, 4, 5], vec![2, 3], vec![6]],
            ),
            (
                "single items that alternate",
                &[0, 1, 0, 1],
                2,
                vec![vec![0, 2], vec![1, 3]],
            ),
            ("no item", &[], 0, vec![]),
        ];
        for (label, group_of, groups, expected) in cases {
            assert_eq!(
                Groups::from_assignment(group_of, groups)
                    .unwrap()
                    .into_vecs(),
                expected,
                "{label}"
            );
        }
    }

    #[test]
    fn columns_in_key_order_group_as_runs_and_out_of_order_give_way() {
        // Rows (1, a), (1, a), (1, b), (2, missing), (2, missing); then the
        // second column decreasing while the first stays equal.
        let words = [0b00111u64];
        let ids = ColumnRef::new(ColumnValues::Int(&[1, 1, 1, 2, 2]), None).unwrap();
        let text = ColumnRef::new(
            ColumnValues::Str {
                offsets: &[0, 1, 2, 3, 3, 3],
                bytes: "aab",
            },
            Some(&words),
        )
        .unwrap();
        assert_eq!(
            ascending_columns(&[ids, text], 0..5).unwrap(),
            Some((vec![0, 0, 1, 2, 2], 3)),
            "in key order"
        );
        assert_eq!(
            ascending_columns(&[ids, text], 1..4).unwrap(),
            Some((vec![0, 1, 2], 3)),
            "rows 1 to 3, numbered from the first"
        );
        let reversed = ColumnRef::new(
            ColumnValues::Str {
                offsets: &[0, 1, 2, 3, 3, 3],
                bytes: "baa",
            },
            Some(&words),
        )
        .unwrap();
        assert_eq!(
            ascending_columns(&[ids, reversed], 0..5).unwrap(),
            None,
            "b before a under an equal first column"
        );
    }
}
