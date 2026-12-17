//! The join of a pair relation (LOOKUP-27): the records of a named
//! intermediate that writes `inner_join` are the matching pairs of its two
//! sides.
//!
//! A counted relation (LOOKUP-29), a named intermediate that writes
//! `repeat`, is the same join with a generated right side: each left record
//! pairs with each whole number from 1 to the count it gives, and the
//! joined record is the left side's fields, then the number.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PairRecords {
    /// Every record of a source port: zero for the driver, or one past a
    /// secondary input's position.
    Source(usize),
    /// The records a row template driving on this intermediate reads: its
    /// filtered records, its derivations complete (ROW-2).
    Intermediate(usize),
    /// The right side of a counted relation, which no relation stores (LOOKUP-29).
    Counted(PairCount),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairCount {
    pub value: PairValue,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairSide {
    pub name: String,
    pub records: PairRecords,
    /// The side's visible fields, in its own layout, in the order they fill
    /// the joined record. A generated side's one field is its number.
    pub columns: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairValue {
    Field(usize),
    /// A column of the plan in [`PairJoin::values`] (LOOKUP-6).
    Value(usize),
}

/// One key pair: the left value and the joined record's field from the
/// right side that it must equal (LOOKUP-9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairKey {
    pub left: PairValue,
    pub right: usize,
    pub path: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PairJoin {
    pub left: PairSide,
    pub right: PairSide,
    pub keys: Vec<PairKey>,
    /// The joined record: the left side's visible fields, then the right side's.
    pub schema: TableSchema,
    /// The values a key's expressions, or a count's, give each left record,
    /// evaluated before the pairing (LOOKUP-6, LOOKUP-29).
    pub values: Option<IntermediateDerivations>,
    /// The pair filter over the joined record, asked of every matching pair
    /// before any derivation is evaluated.
    pub filter: Option<RelationPredicate>,
    pub port: usize,
    pub fields: TableSchema,
}

impl PairJoin {
    pub fn left_width(&self) -> usize {
        self.left.columns.len()
    }
}

/// The port of a record relation (LOOKUP-3). The run fills it once, before any row is
/// built, with the records a row template driving on the intermediate would read (ROW-2).
#[derive(Clone, Debug, PartialEq)]
pub struct RecordPort {
    /// The secondary port the run fills, after the inputs', in the order
    /// the intermediates are derived, as a pair relation's is.
    pub port: usize,
    /// The intermediate's layout columns the port exposes, in order: its
    /// visible stored fields, then its visible derived fields.
    pub columns: Vec<usize>,
    pub fields: TableSchema,
}
