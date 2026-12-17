use super::{ConditionCode as C, Context, Diagnostic};
use crate::json::Value as V;
use crate::{
    csv_source::{Field, ProfileCause},
    value::ColumnType,
};

#[derive(Clone, Copy, Debug)]
pub enum ParquetFinding<'a> {
    Invalid,
    EmptyName {
        field: usize,
    },
    DuplicateName {
        field: &'a str,
    },
    Unsupported {
        field: &'a str,
        stored_type: &'a str,
    },
    Value {
        field: &'a str,
        row: usize,
        value: i64,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum DatasetJsonCause<'a> {
    Malformed,
    Version,
    Member {
        member: &'a str,
        field: Option<usize>,
    },
    FieldName {
        field: &'a Field,
    },
    DataType {
        field: &'a str,
        data_type: &'a str,
    },
    FieldType {
        field: &'a str,
        data_type: &'a str,
        declared: ColumnType,
    },
    Records,
    RowWidth {
        record: usize,
    },
    Cell {
        record: usize,
        field: &'a str,
    },
}

impl DatasetJsonCause<'_> {
    pub fn name(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::Version => "version",
            Self::Member { .. } => "member",
            Self::FieldName { .. } => "field_name",
            Self::DataType { .. } => "data_type",
            Self::FieldType { .. } => "field_type",
            Self::Records => "records",
            Self::RowWidth { .. } => "row_width",
            Self::Cell { .. } => "cell",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum SourceFinding<'a> {
    /// A SAS or Transport input the reader cannot decode (SAS-7).
    Sas {
        dataset: &'a str,
        path: &'a str,
        cause: &'a str,
        field: Option<&'a Field>,
        record: Option<usize>,
    },
    SasEncodingMismatch {
        dataset: &'a str,
        path: &'a str,
        declared: &'a str,
        stored: &'a str,
    },
    /// A Dataset-JSON input the profile cannot read (DSJSON-5).
    DatasetJson {
        dataset: &'a str,
        path: &'a str,
        cause: DatasetJsonCause<'a>,
    },
    /// A Dataset-JSON value that does not parse as its field's type (DSJSON-3).
    DatasetJsonValue {
        dataset: &'a str,
        field: &'a str,
        target: ColumnType,
        value: &'a str,
        record: usize,
        declared: bool,
    },
    Odm {
        dataset: &'a str,
        finding: &'a crate::odm_source::SchemaError,
    },
    OdmValues {
        dataset: &'a str,
        finding: crate::odm_source::MissingValues,
    },
    Csv {
        cause: ProfileCause,
        record: usize,
        field: &'a Field,
        dataset: &'a str,
        path: &'a str,
    },
    UnknownField {
        dataset: &'a str,
        field: &'a str,
    },
    OrdinalCollision {
        dataset: &'a str,
        field: &'a str,
    },
    FieldParse {
        dataset: &'a str,
        field: &'a str,
        target: ColumnType,
        value: &'a str,
        /// The record, counted from 1 after the header.
        record: usize,
    },
    Parquet {
        finding: ParquetFinding<'a>,
        dataset: &'a str,
        path: &'a str,
    },
}
/// SAS keeps records deleted in place until the dataset is rewritten.
const SAS_DELETED_RECORDS_HINT: &str = "rewrite the SAS dataset first, for example with \
    PROC COPY or a DATA step, to remove the records deleted in place";
fn text(value: &str) -> V {
    V::String(value.into())
}
fn field(value: &Field) -> V {
    match value {
        Field::Index(index) => V::from(*index),
        Field::Name(name) => text(name),
    }
}
/// The one text form of a temporal type (VALUE-15).
fn text_form(value: ColumnType) -> Option<&'static str> {
    match value {
        ColumnType::Date => Some("YYYY-MM-DD"),
        ColumnType::DateTime => {
            Some("YYYY-MM-DDThh:mm or YYYY-MM-DDThh:mm:ss, every field zero-padded")
        }
        ColumnType::Time => Some("hh:mm or hh:mm:ss, every field zero-padded"),
        _ => None,
    }
}
fn kind(value: ColumnType) -> &'static str {
    value.name()
}
impl SourceFinding<'_> {
    fn code(self) -> C {
        match self {
            Self::Sas { .. } | Self::SasEncodingMismatch { .. } => C::SasInvalid,
            Self::DatasetJson { .. } => C::DatasetJsonInvalid,
            Self::DatasetJsonValue { .. } => C::DatasetJsonFieldParse,
            Self::Odm { dataset, finding } => finding.finding(dataset).code(),
            Self::OdmValues { dataset, finding } => finding.finding(dataset).code(),
            Self::Csv { cause, .. } => cause.code(),
            Self::UnknownField { .. } => C::SourceTypeUnknownField,
            Self::OrdinalCollision { .. } => C::SourceOrdinalCollision,
            Self::FieldParse { .. } => C::SourceTypeFieldParse,
            Self::Parquet { finding, .. } => match finding {
                ParquetFinding::Invalid => C::ParquetInvalid,
                ParquetFinding::EmptyName { .. } => C::ParquetFieldNameEmpty,
                ParquetFinding::DuplicateName { .. } => C::ParquetFieldNameDuplicate,
                ParquetFinding::Unsupported { .. } => C::ParquetFieldTypeUnsupported,
                ParquetFinding::Value { .. } => C::ParquetFieldValueInvalid,
            },
        }
    }
    pub fn diagnostic(self) -> Diagnostic {
        if let Self::Odm { dataset, finding } = self {
            return finding.finding(dataset).diagnostic();
        }
        if let Self::OdmValues { dataset, finding } = self {
            return finding.finding(dataset).diagnostic();
        }
        let dataset = match self {
            Self::Odm { dataset, .. }
            | Self::OdmValues { dataset, .. }
            | Self::Csv { dataset, .. }
            | Self::UnknownField { dataset, .. }
            | Self::FieldParse { dataset, .. }
            | Self::Parquet { dataset, .. } => dataset,
            Self::Sas { dataset, .. }
            | Self::SasEncodingMismatch { dataset, .. }
            | Self::DatasetJson { dataset, .. }
            | Self::DatasetJsonValue { dataset, .. } => dataset,
            Self::OrdinalCollision { dataset, .. } => dataset,
        };
        let mut context = Context::from([("dataset".into(), text(dataset))]);
        let spec_path = match self {
            Self::SasEncodingMismatch {
                path,
                declared,
                stored,
                ..
            } => {
                context.insert("path".into(), text(path));
                context.insert("cause".into(), text("encoding_mismatch"));
                context.insert("declared_encoding".into(), text(declared));
                context.insert("stored_encoding".into(), text(stored));
                format!("input.{dataset}.encoding")
            }
            Self::Sas {
                path,
                cause,
                field: located,
                record,
                ..
            } => {
                context.insert("path".into(), text(path));
                context.insert("cause".into(), text(cause));
                if let Some(located) = located {
                    context.insert("field".into(), field(located));
                }
                if let Some(record) = record {
                    context.insert("record".into(), V::from(record));
                }
                if cause == "deleted_records" {
                    context.insert("hint".into(), text(SAS_DELETED_RECORDS_HINT));
                }
                // A `types` entry the field's storage does not admit fails
                // at the entry, as an unknown field does (SAS-3).
                match (cause, located) {
                    ("field_type", Some(Field::Name(name))) => {
                        format!("input.{dataset}.types.{name}")
                    }
                    _ => format!("input.{dataset}.path"),
                }
            }
            Self::DatasetJson { path, cause, .. } => {
                context.insert("path".into(), text(path));
                context.insert("cause".into(), text(cause.name()));
                match cause {
                    DatasetJsonCause::Malformed
                    | DatasetJsonCause::Version
                    | DatasetJsonCause::Records => {}
                    DatasetJsonCause::Member { member, field } => {
                        context.insert("member".into(), text(member));
                        if let Some(field) = field {
                            context.insert("field".into(), V::from(field));
                        }
                    }
                    DatasetJsonCause::FieldName { field: named } => {
                        context.insert("field".into(), field(named));
                    }
                    DatasetJsonCause::DataType { field, data_type } => {
                        context.insert("field".into(), text(field));
                        context.insert("data_type".into(), text(data_type));
                    }
                    DatasetJsonCause::FieldType {
                        field,
                        data_type,
                        declared,
                    } => {
                        context.insert("field".into(), text(field));
                        context.insert("data_type".into(), text(data_type));
                        context.insert("type".into(), text(kind(declared)));
                        return Diagnostic::new(
                            self.code(),
                            vec![format!("input.{dataset}.types.{field}")],
                            context,
                        );
                    }
                    DatasetJsonCause::RowWidth { record } => {
                        context.insert("record".into(), V::from(record));
                    }
                    DatasetJsonCause::Cell { record, field } => {
                        context.insert("record".into(), V::from(record));
                        context.insert("field".into(), text(field));
                    }
                }
                format!("input.{dataset}.path")
            }
            Self::DatasetJsonValue {
                field,
                target,
                value,
                record,
                declared,
                ..
            } => {
                context.insert("field".into(), text(field));
                context.insert("type".into(), text(kind(target)));
                context.insert("value".into(), text(value));
                context.insert("record".into(), V::from(record));
                if let Some(form) = text_form(target) {
                    context.insert(
                        "hint".into(),
                        text(&format!("a {} is written {form}", kind(target))),
                    );
                }
                if declared {
                    format!("input.{dataset}.types.{field}")
                } else {
                    format!("input.{dataset}.path")
                }
            }
            Self::OrdinalCollision { field, .. } => {
                context.insert("field".into(), text(field));
                format!("input.{dataset}.ordinal")
            }
            Self::Odm { .. } | Self::OdmValues { .. } => {
                unreachable!("ODM has its own complete projection")
            }
            Self::Csv {
                cause,
                record,
                field,
                path,
                ..
            } => {
                context.insert("path".into(), text(path));
                context.insert("record".into(), V::from(record));
                context.insert("field".into(), self::field(field));
                // Whether the input declares the mark tells a mark it does
                // not declare from a declared one that is absent (CSV-10).
                if let ProfileCause::ByteOrderMark { declared } = cause {
                    context.insert("declared".into(), V::Bool(declared));
                }
                format!("input.{dataset}.path")
            }
            // The undeclared field is the identifier the input's types write.
            Self::UnknownField { field, .. } => {
                context.insert("field".into(), text(field));
                context.insert("identifier".into(), text(field));
                format!("input.{dataset}.types.{field}")
            }
            Self::FieldParse {
                field,
                target,
                value,
                record,
                ..
            } => {
                context.insert("field".into(), text(field));
                context.insert("type".into(), text(kind(target)));
                context.insert("value".into(), text(value));
                context.insert("record".into(), V::from(record));
                if let Some(form) = text_form(target) {
                    context.insert(
                        "hint".into(),
                        text(&format!("a {} is written {form}", kind(target))),
                    );
                }
                format!("input.{dataset}.types.{field}")
            }
            Self::Parquet { finding, path, .. } => {
                context.insert("path".into(), text(path));
                match finding {
                    ParquetFinding::Invalid => {}
                    ParquetFinding::EmptyName { field } => {
                        context.insert("field".into(), V::from(field));
                    }
                    ParquetFinding::DuplicateName { field } => {
                        context.insert("field".into(), text(field));
                    }
                    ParquetFinding::Unsupported { field, stored_type } => {
                        context.insert("field".into(), text(field));
                        context.insert("stored_type".into(), text(stored_type));
                    }
                    // The position of an input record is its `record`, as
                    // a CSV or ODM failure names it (PARQUET-9, #3030 D200).
                    ParquetFinding::Value { field, row, value } => {
                        context.insert("field".into(), text(field));
                        context.insert("record".into(), V::from(row));
                        context.insert("value".into(), V::from(value));
                    }
                }
                format!("input.{dataset}.path")
            }
        };
        Diagnostic::new(self.code(), vec![spec_path], context)
    }
}

pub fn source_diagnostics<'a>(
    findings: &'a [SourceFinding<'a>],
) -> impl ExactSizeIterator<Item = Diagnostic> + 'a {
    findings.iter().map(|finding| finding.diagnostic())
}
