//! The result type of an expression (EXPR-14): the runtime types its
//! non-missing results can take, decided before any data is read.

use crate::value::{ColumnType, Value, ValueType};

const fn bit(kind: ValueType) -> u8 {
    match kind {
        ValueType::Str => 1,
        ValueType::Int => 2,
        ValueType::Float => 4,
        ValueType::Date => 8,
        ValueType::DateTime => 16,
        ValueType::Bool => 32,
        ValueType::Time => 64,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultType(u8);

impl ResultType {
    pub const MISSING: Self = Self(0);
    /// A name no declaration types yet: any type.
    pub const UNKNOWN: Self = Self(127);
    pub const STR: Self = Self::of(ValueType::Str);
    pub const INT: Self = Self::of(ValueType::Int);
    pub const FLOAT: Self = Self::of(ValueType::Float);
    pub const DATE: Self = Self::of(ValueType::Date);
    pub const DATETIME: Self = Self::of(ValueType::DateTime);
    pub const TIME: Self = Self::of(ValueType::Time);
    pub const NUMBER: Self = Self(bit(ValueType::Int) | bit(ValueType::Float));

    pub const fn of(kind: ValueType) -> Self {
        Self(bit(kind))
    }
    pub fn column(kind: ColumnType) -> Self {
        Self::of(kind.into())
    }
    pub fn of_value(value: &Value) -> Self {
        value.value_type().map_or(Self::MISSING, Self::of)
    }
    pub fn declared(kind: Option<ColumnType>) -> Self {
        kind.map_or(Self::UNKNOWN, Self::column)
    }
    pub fn known(kind: Option<ValueType>) -> Self {
        kind.map_or(Self::UNKNOWN, Self::of)
    }
    pub fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub fn contains(self, kind: ValueType) -> bool {
        self.0 & bit(kind) != 0
    }
    pub fn is_missing(self) -> bool {
        self == Self::MISSING
    }
    /// The member types, in VALUE-1 order.
    pub fn types(self) -> impl Iterator<Item = ValueType> {
        ValueType::ALL
            .into_iter()
            .filter(move |&kind| self.contains(kind))
    }
    pub fn single(self) -> Option<ValueType> {
        let mut types = self.types();
        let first = types.next()?;
        types.next().is_none().then_some(first)
    }
    pub fn column_type(self) -> Option<ColumnType> {
        ColumnType::from_name(self.single()?.name())
    }
    pub fn numeric(self) -> Self {
        Self(self.0 & Self::NUMBER.0)
    }
    pub fn is_numeric(self) -> bool {
        !self.is_missing() && self.numeric() == self
    }
    /// A type decided per value keeps its raw values; its slot in a donor
    /// layout is one no reader takes as a promise.
    pub fn layout(self) -> ColumnType {
        self.column_type().unwrap_or(if self.is_numeric() {
            ColumnType::Float
        } else {
            ColumnType::Str
        })
    }
    /// Whether some non-missing result can convert to `target` under VALUE-3.
    pub fn converts_to(self, target: ColumnType) -> bool {
        self.is_missing()
            || self
                .types()
                .any(|kind| crate::conversion::convertible(kind, target))
    }
    /// Whether some pair of member types is mutually comparable under VALUE-19.
    pub fn comparable(self, other: Self) -> bool {
        let comparable = |left: ValueType, right: ValueType| {
            left == right
                || matches!(
                    (left, right),
                    (
                        ValueType::Int | ValueType::Float,
                        ValueType::Int | ValueType::Float
                    )
                )
        };
        self.is_missing()
            || other.is_missing()
            || self
                .types()
                .any(|left| other.types().any(|right| comparable(left, right)))
    }
    /// Whether an order term over values of this type is refused before any
    /// record is read (VALUE-22). A type no source decides yet is compared
    /// with nothing.
    pub fn unordered(self) -> bool {
        self != Self::UNKNOWN
            && self.types().any(|left| {
                self.types()
                    .any(|right| !crate::value::comparable_types(left, right))
            })
    }
    pub fn name(self) -> String {
        if self.is_missing() {
            return "missing".into();
        }
        self.types()
            .map(ValueType::name)
            .collect::<Vec<_>>()
            .join(" or ")
    }
}

impl From<ColumnType> for ResultType {
    fn from(kind: ColumnType) -> Self {
        Self::column(kind)
    }
}

impl From<ValueType> for ResultType {
    fn from(kind: ValueType) -> Self {
        Self::of(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_type_is_single_and_a_set_is_decided_per_value() {
        assert_eq!(ResultType::INT.column_type(), Some(ColumnType::Int));
        assert_eq!(ResultType::of(ValueType::Bool).column_type(), None);
        assert_eq!(ResultType::NUMBER.single(), None);
        assert_eq!(ResultType::NUMBER.layout(), ColumnType::Float);
        assert_eq!(
            ResultType::INT.or(ResultType::STR).layout(),
            ColumnType::Str
        );
        assert_eq!(ResultType::MISSING.or(ResultType::DATE), ResultType::DATE);
        assert_eq!(ResultType::NUMBER.name(), "int or float");
        assert_eq!(ResultType::MISSING.name(), "missing");
    }

    #[test]
    fn conversion_fails_only_when_every_member_meets_a_fail_cell() {
        assert!(!ResultType::INT.converts_to(ColumnType::Date));
        assert!(!ResultType::NUMBER.converts_to(ColumnType::DateTime));
        assert!(!ResultType::DATE.converts_to(ColumnType::DateTime));
        assert!(!ResultType::of(ValueType::Bool).converts_to(ColumnType::Str));
        assert!(ResultType::INT
            .or(ResultType::STR)
            .converts_to(ColumnType::Date));
        assert!(ResultType::STR.converts_to(ColumnType::Date));
        assert!(ResultType::FLOAT.converts_to(ColumnType::Int));
        assert!(ResultType::MISSING.converts_to(ColumnType::Date));
        assert!(ResultType::UNKNOWN.converts_to(ColumnType::Int));
    }

    #[test]
    fn comparison_fails_only_when_no_member_pair_compares() {
        assert!(ResultType::INT.comparable(ResultType::FLOAT));
        assert!(!ResultType::NUMBER.comparable(ResultType::STR));
        assert!(!ResultType::DATE.comparable(ResultType::DATETIME));
        assert!(ResultType::of(ValueType::Bool).comparable(ResultType::of(ValueType::Bool)));
        assert!(ResultType::MISSING.comparable(ResultType::DATE));
        assert!(ResultType::UNKNOWN.comparable(ResultType::DATE));
    }
}
