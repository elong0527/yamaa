//! The input fields a check took on trust: what only the inputs' files say.

use crate::table::Table;

/// The columns of the unverified table, in order; [`UnverifiedField`]
/// describes them.
pub const UNVERIFIED_COLUMNS: &[&str] = &["name", "dataset", "field"];

/// One field a check could not verify: a field the specification reads, or
/// types under an input's `types`, of an input whose file alone says which
/// fields it stores.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnverifiedField {
    /// What the specification is named by, as
    /// [`ProgressEvent::name`](crate::ProgressEvent::name) names it.
    pub name: String,
    /// The input that must store the field; none for a bare name no output
    /// column takes, which a run always refuses, naming the cause the
    /// driver input's fields decide (NAME-3).
    pub dataset: Option<String>,
    pub field: String,
}

pub(crate) fn named(
    name: &str,
    fields: Vec<yamaa_core::specification::UnverifiedField>,
) -> impl Iterator<Item = UnverifiedField> + '_ {
    fields.into_iter().map(|field| UnverifiedField {
        name: name.to_owned(),
        dataset: field.dataset,
        field: field.field,
    })
}

pub(crate) fn table(fields: &[UnverifiedField]) -> Table {
    use yamaa_adapters::public_table::{PublicColumn, PublicTable};

    let columns: [PublicColumn; UNVERIFIED_COLUMNS.len()] = [
        PublicColumn::Str(fields.iter().map(|row| Some(row.name.as_str())).collect()),
        PublicColumn::Str(fields.iter().map(|row| row.dataset.as_deref()).collect()),
        PublicColumn::Str(fields.iter().map(|row| Some(row.field.as_str())).collect()),
    ];
    let columns = UNVERIFIED_COLUMNS
        .iter()
        .copied()
        .zip(columns)
        .map(|(name, column)| (name.to_owned(), column))
        .collect();
    Table::from_public(PublicTable::new(columns).expect("the unverified columns form one table"))
}
