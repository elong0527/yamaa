//! One cause per lookup fault, whichever kind of lookup raises it (LOOKUP-25):
//! an implicit join, a named intermediate or an aggregate.
use super::{ConditionCode as C, Context, Diagnostic};
use crate::expression_table::Verb;
use crate::json::Value as JsonValue;
use crate::result_type::ResultType;

fn text(value: &str) -> JsonValue {
    JsonValue::String(value.into())
}

fn texts(values: &[&str]) -> JsonValue {
    JsonValue::Array(values.iter().map(|value| text(value)).collect())
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Owner<'a> {
    Intermediate(&'a str),
    Source(&'a str),
    Window(&'a str),
    Unnamed,
}

impl Owner<'_> {
    pub(crate) fn add(self, context: &mut Context) {
        match self {
            Self::Intermediate(name) => {
                context.insert("intermediate".into(), text(name));
            }
            Self::Source(variable) => {
                context.insert("variable".into(), text(variable));
            }
            Self::Window(operation) => {
                context.insert("operation".into(), text(operation));
            }
            Self::Unnamed => {}
        }
    }
}

/// A key pair whose two sides cannot compare (LOOKUP-9).
pub(crate) fn key_type(
    path: &str,
    owner: Owner<'_>,
    source: &str,
    expected: ResultType,
    actual: ResultType,
) -> Diagnostic {
    let mut context: Context = [
        ("source".into(), text(source)),
        ("expected".into(), text(&expected.name())),
        ("actual".into(), text(&actual.name())),
    ]
    .into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupKeyType, vec![path.into()], context)
}

/// A read of an input that declares no `key` (LOOKUP-1, LOOKUP-5; D23, D63).
pub(crate) fn undeclared_input_key(
    path: &str,
    dataset: &str,
    aggregate: bool,
    pair: bool,
) -> Diagnostic {
    let hint = match (pair, aggregate) {
        (true, _) => "read it through a named intermediate or an aggregate with a `key` of its own",
        (false, true) => "declare `key` on the input or on the aggregate",
        (false, false) => "declare `key` on the input",
    };
    Diagnostic::new(
        C::LookupNoApplicableKeys,
        vec![path.into()],
        [
            ("dataset".into(), text(dataset)),
            ("hint".into(), text(hint)),
        ]
        .into(),
    )
}

/// An intermediate read as a lookup without `key` (LOOKUP-3, ROW-2). The
/// record is the schema's own for a missing required field.
pub(crate) fn key_required(path: &str) -> Diagnostic {
    Diagnostic::new(
        C::IntermediateKeyRequired,
        vec![path.into()],
        [
            ("field".into(), text("key")),
            ("class".into(), text("intermediate_class")),
        ]
        .into(),
    )
}

pub(crate) fn empty_key(path: &str, owner: Owner<'_>, dataset: &str) -> Diagnostic {
    let mut context: Context = [
        ("dataset".into(), text(dataset)),
        ("expected".into(), text("at least one match pair")),
    ]
    .into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupEmptyKey, vec![path.into()], context)
}

pub(crate) fn donor_key_reference(path: &str, owner: Owner<'_>, identifier: &str) -> Diagnostic {
    let mut context: Context = [("identifier".into(), text(identifier))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupDonorKeyReference, vec![path.into()], context)
}

pub(crate) fn match_value_reference(path: &str, owner: Owner<'_>, identifier: &str) -> Diagnostic {
    let mut context: Context = [("identifier".into(), text(identifier))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupMatchValueReference, vec![path.into()], context)
}

pub(crate) fn range_declaration(path: &str, owner: Owner<'_>) -> Diagnostic {
    let mut context: Context = [("expected".into(), text("at least one of lower, upper"))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupRangeDeclaration, vec![path.into()], context)
}

pub(crate) fn range_reference(path: &str, owner: Owner<'_>, identifier: &str) -> Diagnostic {
    let mut context: Context = [("identifier".into(), text(identifier))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupRangeReference, vec![path.into()], context)
}

/// `order_by` without `keep`, or `keep` without `order_by`; or an
/// aggregate's reducer field beside an expression that does not read it,
/// or `STR_JOIN` without the fields it needs (LOOKUP-10).
pub(crate) fn selection_unpaired(
    path: &str,
    owner: Owner<'_>,
    declared: &[&str],
    missing: &[&str],
) -> Diagnostic {
    let mut context: Context = [
        ("declared".into(), texts(declared)),
        ("missing".into(), texts(missing)),
    ]
    .into();
    match owner {
        Owner::Source(_) => {
            context.insert("operation".into(), text(Verb::Source.name()));
        }
        owner => owner.add(&mut context),
    }
    Diagnostic::new(C::LookupSelectionUnpaired, vec![path.into()], context)
}

/// An order term whose field holds values of types that do not all compare under VALUE-19,
/// a type with itself included, so the term orders nothing (VALUE-22).
pub(crate) fn order_term_type(
    path: &str,
    owner: Owner<'_>,
    identifier: &str,
    actual: ResultType,
) -> Diagnostic {
    let mut context: Context = [
        ("identifier".into(), text(identifier)),
        ("actual".into(), text(&actual.name())),
    ]
    .into();
    owner.add(&mut context);
    Diagnostic::new(C::OrderTermType, vec![path.into()], context)
}

/// `order_by` or `keep` beside a nearest selection, which replaces them (LOOKUP-26).
pub(crate) fn nearest_beside_selection(
    paths: Vec<String>,
    owner: Owner<'_>,
    construct: &str,
) -> Diagnostic {
    let mut context: Context = [("construct".into(), text(construct))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupNearestSelection, paths, context)
}

pub(crate) fn nearest_source_reference(
    path: &str,
    owner: Owner<'_>,
    identifier: &str,
) -> Diagnostic {
    let mut context: Context = [("identifier".into(), text(identifier))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupNearestSourceReference, vec![path.into()], context)
}

pub(crate) fn nearest_source_type(
    path: &str,
    owner: Owner<'_>,
    identifier: &str,
    actual: ResultType,
) -> Diagnostic {
    let mut context: Context = [
        ("identifier".into(), text(identifier)),
        ("actual".into(), text(&actual.name())),
        ("permitted".into(), texts(&["date", "datetime"])),
    ]
    .into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupNearestSourceType, vec![path.into()], context)
}

pub(crate) fn nearest_reference_type(
    path: &str,
    owner: Owner<'_>,
    expected: ResultType,
    actual: ResultType,
) -> Diagnostic {
    let mut context: Context = [
        ("expected".into(), text(&expected.name())),
        ("actual".into(), text(&actual.name())),
    ]
    .into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupNearestReferenceType, vec![path.into()], context)
}

/// What a pivot admits none of beside it (LOOKUP-28).
pub(crate) fn pivot_construct(paths: Vec<String>, owner: Owner<'_>, construct: &str) -> Diagnostic {
    let hint = match construct {
        "columns" => "it is written beside pivot, whose fields list is the only fields a read through the intermediate names; delete columns",
        "require_match" => "it is written beside pivot, where it would require every listed field on every row; verify one field with a column verification such as not_missing",
        _ => "it is the relation of a pivot, which reads an input or an intermediate's records",
    };
    let mut context: Context = [
        ("construct".into(), text(construct)),
        ("hint".into(), text(hint)),
    ]
    .into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupPivotConstruct, paths, context)
}

pub(crate) fn pivot_no_fields(path: &str, owner: Owner<'_>) -> Diagnostic {
    let mut context: Context = [("expected".into(), text("at least one field"))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupPivotNoFields, vec![path.into()], context)
}

pub(crate) fn pivot_field_duplicate(path: &str, owner: Owner<'_>, identifier: &str) -> Diagnostic {
    let mut context: Context = [("identifier".into(), text(identifier))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupPivotFieldDuplicate, vec![path.into()], context)
}

pub(crate) fn pivot_field_reference(path: &str, owner: Owner<'_>, identifier: &str) -> Diagnostic {
    let mut context: Context = [("identifier".into(), text(identifier))].into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupPivotFieldReference, vec![path.into()], context)
}

pub(crate) fn pivot_name_type(
    path: &str,
    owner: Owner<'_>,
    identifier: &str,
    actual: ResultType,
) -> Diagnostic {
    let mut context: Context = [
        ("identifier".into(), text(identifier)),
        ("actual".into(), text(&actual.name())),
        ("permitted".into(), texts(&["str"])),
    ]
    .into();
    owner.add(&mut context);
    Diagnostic::new(C::LookupPivotNameType, vec![path.into()], context)
}

/// What a pair relation's `inner_join` admits none of beside it (LOOKUP-27).
pub(crate) fn pair_construct(
    paths: Vec<String>,
    intermediate: &str,
    construct: &str,
) -> Diagnostic {
    let hint = if construct == "SELF" {
        "a side of a pair relation is an input or an intermediate a row template could drive on, never SELF"
    } else {
        "it is written beside inner_join, and a pair relation selects nothing, ranges over nothing and answers no absence; select among its records in an intermediate whose dataset names it"
    };
    Diagnostic::new(
        C::LookupPairConstruct,
        paths,
        [
            ("intermediate".into(), text(intermediate)),
            ("construct".into(), text(construct)),
            ("hint".into(), text(hint)),
        ]
        .into(),
    )
}

pub(crate) fn pair_required(path: &str, field: &str) -> Diagnostic {
    Diagnostic::new(
        if field == "key" {
            C::LookupPairKeyRequired
        } else {
            C::LookupPairDerivationsRequired
        },
        vec![path.into()],
        [
            ("field".into(), text(field)),
            ("class".into(), text("intermediate_class")),
        ]
        .into(),
    )
}

pub(crate) fn pair_side(path: &str, side: &str, fields: &[&str], current: &[String]) -> Diagnostic {
    let mut finding = side_finding(C::LookupPairSide, path, side, fields);
    if !current.is_empty() {
        let reads: Vec<_> = current.iter().map(String::as_str).collect();
        finding.context.insert("current".into(), texts(&reads));
        finding.context.insert(
            "hint".into(),
            text("a side keeps the same records for every pair; relate the two sides in the pair relation's key or filter"),
        );
    }
    finding
}

pub(crate) fn records_side(
    path: &str,
    relation: &str,
    fields: &[&str],
    current: &[String],
) -> Diagnostic {
    let mut finding = side_finding(C::LookupRecordsSide, path, relation, fields);
    if !current.is_empty() {
        let reads: Vec<_> = current.iter().map(String::as_str).collect();
        finding.context.insert("current".into(), texts(&reads));
        finding.context.insert(
            "hint".into(),
            text(&format!(
                "a record relation keeps the same records for every row; narrow by the current row in the filter or key of the intermediate that reads {relation}"
            )),
        );
    } else if fields.contains(&"dataset") {
        finding.context.insert(
            "hint".into(),
            text(&format!(
                "a record relation reads an input, never another intermediate; declare {relation} over the input, with the filter and derivations it needs"
            )),
        );
    } else {
        finding.context.insert(
            "hint".into(),
            text(&format!(
                "a record relation matches and selects nothing; match or select among its records in the intermediate that reads {relation}"
            )),
        );
    }
    finding
}

pub(crate) fn records_field_type(path: &str, relation: &str, columns: &[&str]) -> Diagnostic {
    field_type_finding(C::LookupRecordsFieldType, path, relation, columns)
}

fn side_finding(code: C, path: &str, side: &str, fields: &[&str]) -> Diagnostic {
    Diagnostic::new(
        code,
        vec![path.into()],
        [
            ("intermediate".into(), text(side)),
            ("fields".into(), texts(fields)),
        ]
        .into(),
    )
}

pub(crate) fn pair_side_repeated(
    inner_join: String,
    dataset: String,
    identifier: &str,
) -> Diagnostic {
    Diagnostic::new(
        C::LookupPairSideRepeated,
        vec![inner_join, dataset],
        [("identifier".into(), text(identifier))].into(),
    )
}

pub(crate) fn pair_field_type(path: &str, intermediate: &str, columns: &[&str]) -> Diagnostic {
    field_type_finding(C::LookupPairFieldType, path, intermediate, columns)
}

/// Fields of a relation read as a row driver's records that have no one column type (EXPR-14).
fn field_type_finding(code: C, path: &str, intermediate: &str, columns: &[&str]) -> Diagnostic {
    Diagnostic::new(
        code,
        vec![path.into()],
        [
            ("intermediate".into(), text(intermediate)),
            ("columns".into(), texts(columns)),
        ]
        .into(),
    )
}

pub(crate) fn pair_key_reference(path: &str, intermediate: &str, identifier: &str) -> Diagnostic {
    Diagnostic::new(
        C::LookupPairKeyReference,
        vec![path.into()],
        [
            ("intermediate".into(), text(intermediate)),
            ("identifier".into(), text(identifier)),
        ]
        .into(),
    )
}

pub(crate) fn pair_key_type(
    path: &str,
    intermediate: &str,
    source: &str,
    expected: ResultType,
    actual: ResultType,
) -> Diagnostic {
    Diagnostic::new(
        C::LookupPairKeyType,
        vec![path.into()],
        [
            ("intermediate".into(), text(intermediate)),
            ("source".into(), text(source)),
            ("expected".into(), text(&expected.name())),
            ("actual".into(), text(&actual.name())),
        ]
        .into(),
    )
}

pub(crate) fn pair_reference(path: &str, intermediate: &str, identifier: &str) -> Diagnostic {
    Diagnostic::new(
        C::LookupPairReference,
        vec![path.into()],
        [
            ("intermediate".into(), text(intermediate)),
            ("identifier".into(), text(identifier)),
        ]
        .into(),
    )
}

/// What a counted relation's `repeat` admits none of beside it (LOOKUP-29).
pub(crate) fn repeat_construct(
    paths: Vec<String>,
    intermediate: &str,
    construct: &str,
) -> Diagnostic {
    let hint = if construct == "SELF" {
        "a counted relation repeats the records of an input or an intermediate a row template could drive on, never SELF"
    } else {
        "it is written beside repeat, and a counted relation is read as an input is; match, select or pivot its records in an intermediate whose dataset names it"
    };
    Diagnostic::new(
        C::LookupRepeatConstruct,
        paths,
        [
            ("intermediate".into(), text(intermediate)),
            ("construct".into(), text(construct)),
            ("hint".into(), text(hint)),
        ]
        .into(),
    )
}

pub(crate) fn repeat_index(path: &str, intermediate: &str, identifier: &str) -> Diagnostic {
    Diagnostic::new(
        C::LookupRepeatIndex,
        vec![path.into()],
        [
            ("intermediate".into(), text(intermediate)),
            ("identifier".into(), text(identifier)),
        ]
        .into(),
    )
}

pub(crate) fn repeat_count_reference(
    path: &str,
    intermediate: &str,
    identifier: &str,
) -> Diagnostic {
    Diagnostic::new(
        C::LookupRepeatCountReference,
        vec![path.into()],
        [
            ("intermediate".into(), text(intermediate)),
            ("identifier".into(), text(identifier)),
        ]
        .into(),
    )
}

pub(crate) fn repeat_count_type(path: &str, intermediate: &str, actual: ResultType) -> Diagnostic {
    Diagnostic::new(
        C::LookupRepeatCountType,
        vec![path.into()],
        [
            ("intermediate".into(), text(intermediate)),
            ("expected".into(), text(&ResultType::INT.name())),
            ("actual".into(), text(&actual.name())),
        ]
        .into(),
    )
}

/// `require_match: true` beside a declared absence value (LOOKUP-24).
pub(crate) fn absence_conflict(
    answer: String,
    require_match: String,
    owner: Owner<'_>,
    dataset: &str,
) -> Diagnostic {
    let mut context: Context = [("dataset".into(), text(dataset))].into();
    owner.add(&mut context);
    Diagnostic::new(
        C::LookupAbsenceConflict,
        vec![answer, require_match],
        context,
    )
}
