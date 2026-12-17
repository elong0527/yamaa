//! A lookup's `between` range (LOOKUP-9). The bounds are fields of the
//! lookup's relation; the value is a value of the current row.
use super::*;
use crate::{
    dataset::{
        CurrentField, CurrentRead, Intermediate, IntermediateSource, RelationRange,
        RelationRangeBound, RelationRangeError, SecondarySource,
    },
    diagnostic::{
        lookup::{self, Owner},
        Diagnostic,
    },
    value::ValueType,
};

#[derive(Clone, Debug)]
pub(super) struct Declaration {
    pub value: String,
    /// The output column `value` spells by another name than its bare one
    /// (D313).
    bare: Option<String>,
    lower: Option<String>,
    upper: Option<String>,
    closed: crate::expression_table::Closed,
    path: String,
}

pub(super) type Bounds = (Option<RelationRangeBound>, Option<RelationRangeBound>);

pub(super) type BoundField<'a> = &'a dyn Fn(&str) -> Option<(usize, Option<ColumnType>)>;

impl Declaration {
    pub(super) fn from_tree(
        spec: &ast::Spec,
        between: &ast::Between,
    ) -> Result<Self, PrepareError> {
        let name = |e| checks::name(spec, e).map(String::from);
        Ok(Self {
            value: name(between.value).ok_or(PrepareError::Internal)?,
            bare: name(between.value)
                .as_deref()
                .and_then(|value| super::match_values::bare_column(spec, value))
                .map(String::from),
            lower: between.lower.and_then(name),
            upper: between.upper.and_then(name),
            closed: between.closed,
            path: checks::render(spec, between.meta),
        })
    }
    pub(super) fn path(&self) -> &str {
        &self.path
    }
    pub(super) fn bounds_finding(&self, owner: Owner<'_>) -> Option<Diagnostic> {
        (self.lower.is_none() && self.upper.is_none())
            .then(|| lookup::range_declaration(&self.path, owner))
    }
    /// A bound naming no admitted field fails, after every bound is tried.
    pub(super) fn bind_bounds(
        &self,
        owner: Owner<'_>,
        donor: &TableSchema,
        donor_kind: &dyn Fn(usize) -> Option<ColumnType>,
        admits: &dyn Fn(usize) -> bool,
        findings: &mut Vec<Diagnostic>,
    ) -> Option<Bounds> {
        let field = |name: &str| {
            donor
                .columns()
                .iter()
                .enumerate()
                .find(|(column, field)| field.name == name && admits(*column))
                .map(|(column, _)| (column, donor_kind(column)))
        };
        self.bind_bounds_by(owner, &field, findings)
    }
    pub(super) fn bind_bounds_by(
        &self,
        owner: Owner<'_>,
        field: BoundField<'_>,
        findings: &mut Vec<Diagnostic>,
    ) -> Option<Bounds> {
        let before = findings.len();
        let mut bound = |name: &Option<String>| {
            let name = name.as_ref()?;
            let found = field(name).map(|(column, kind)| RelationRangeBound {
                column,
                identifier: name.clone(),
                kind: kind.map(Into::into),
            });
            if found.is_none() {
                findings.push(lookup::range_reference(&self.path, owner, name));
            }
            found
        };
        let lower = bound(&self.lower);
        let upper = bound(&self.upper);
        (findings.len() == before).then_some((lower, upper))
    }
    /// A value qualified by `driver`, the named intermediate whose records
    /// build the row, reads the record that built the row at its input's
    /// record port, as the driver's qualifier always does (LOOKUP-1,
    /// LOOKUP-2), never a selection of the intermediate.
    pub(super) fn current_value(
        &self,
        catalog: &Catalog,
        donors: binder::Donors<'_>,
        driver: Option<&str>,
        available: Option<&[usize]>,
        edges: &mut Vec<usize>,
    ) -> Result<Option<(CurrentRead, Option<ValueType>)>, BindError> {
        let binder::Donors {
            secondary,
            items: intermediates,
            inputs,
            ..
        } = donors;
        let name = self.value.as_str();
        let Some((qualifier, field)) = name.split_once('.') else {
            return Ok(match catalog.bind(name) {
                Some(reference_binding::Binding::Output {
                    column,
                    column_type,
                }) if available.is_none_or(|available| available.contains(&column)) => {
                    edges.push(column);
                    Some((CurrentRead::Output(column), column_type.map(Into::into)))
                }
                _ => None,
            });
        };
        if let Some((index, input)) = secondary
            .iter()
            .enumerate()
            .find(|(_, source)| source.name == qualifier)
        {
            return Ok(input
                .schema
                .columns()
                .iter()
                .position(|column| column.name == field)
                .map(|column| {
                    (
                        CurrentRead::Record {
                            source: index + 1,
                            column,
                        },
                        inputs
                            .kind_of(&input.name, field, input.schema.columns()[column].kind)
                            .map(Into::into),
                    )
                }));
        }
        if let Some((index, item)) = intermediates.iter().enumerate().find_map(|(index, item)| {
            item.as_ref()
                .filter(|item| item.identifier == qualifier)
                .map(|item| (index, item))
        }) {
            let Some(column) = item.source_column(secondary, field) else {
                return Ok(None);
            };
            if driver == Some(qualifier) {
                return Ok(stored_record(item, column).map(|source| {
                    (
                        CurrentRead::Record { source, column },
                        inputs.source_kind(item, secondary, column).map(Into::into),
                    )
                }));
            }
            edges.extend(row_intermediates::dependencies(index, intermediates)?);
            return Ok(Some((
                CurrentRead::Intermediate { index, column },
                inputs.source_kind(item, secondary, column).map(Into::into),
            )));
        }
        // The catalog's own dataset is the primary input, record port 0.
        Ok(match catalog.bind(name) {
            Some(reference_binding::Binding::Dataset {
                dataset: 0,
                field,
                column_type,
            }) => Some((
                CurrentRead::Record {
                    source: 0,
                    column: field,
                },
                column_type.map(Into::into),
            )),
            _ => None,
        })
    }
    pub(super) fn finish(
        &self,
        read: CurrentRead,
        kind: Option<ValueType>,
        (lower, upper): Bounds,
        owner: Owner<'_>,
    ) -> Result<Result<RelationRange, Diagnostic>, BindError> {
        match RelationRange::new(
            self.path.clone(),
            CurrentField {
                read,
                identifier: self.value.clone(),
            },
            kind,
            lower,
            upper,
            self.closed,
        ) {
            Ok(range) => Ok(Ok(range)),
            Err(RelationRangeError::Incomparable(types)) => {
                let mut diagnostic = types.diagnostic_for(&self.path, None);
                owner.add(&mut diagnostic.context);
                Ok(Err(diagnostic))
            }
            Err(_) => Err(BindError::Internal),
        }
    }
    pub(super) fn unknown_value(&self, owner: Owner<'_>) -> Diagnostic {
        let mut finding =
            lookup::range_reference(&format!("{}.value", self.path), owner, &self.value);
        if let Some(bare) = &self.bare {
            finding.context.insert(
                "hint".into(),
                crate::json::Value::String(super::match_values::bare_column_hint(bare)),
            );
        }
        finding
    }
    /// In 1.0 a bare name is an output column alone (NAME-3), so such a value
    /// names nothing a row holds, whatever field an input stores (LOOKUP-9).
    pub(super) fn names_no_column(&self, catalog: &Catalog) -> bool {
        !self.value.contains('.')
            && !matches!(
                catalog.bind(&self.value),
                Some(reference_binding::Binding::Output { .. })
            )
    }
    /// A field `driver` derives is a value of the row (ROW-2), but a range
    /// value reads only the stored record that built the row, so the read is
    /// refused as unsupported.
    pub(super) fn names_derived_driver_field(
        &self,
        driver: &str,
        secondary: &[SecondarySource],
        intermediates: &[Option<Intermediate>],
    ) -> bool {
        self.value
            .split_once('.')
            .filter(|(qualifier, _)| *qualifier == driver)
            .and_then(|(_, field)| {
                let item = intermediates
                    .iter()
                    .flatten()
                    .find(|item| item.identifier == driver)?;
                let column = item.source_column(secondary, field)?;
                Some(stored_record(item, column).is_none())
            })
            .unwrap_or(false)
    }
}

fn stored_record(item: &Intermediate, column: usize) -> Option<usize> {
    if item
        .derivations
        .as_ref()
        .is_some_and(|derived| column >= derived.stored_columns)
    {
        return None;
    }
    match item.source {
        IntermediateSource::Input(index) => Some(index + 1),
        IntermediateSource::Primary { .. } => Some(0),
        IntermediateSource::SelfRows { .. } | IntermediateSource::Pairs(_) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RowDriver {
    pub port: usize,
    pub intermediate: Option<usize>,
}
impl RowDriver {
    pub(super) const BASE: Self = Self {
        port: 0,
        intermediate: None,
    };
    pub(super) fn of(mode: &RowMode) -> Self {
        Self {
            port: mode.source_index(),
            intermediate: match mode {
                RowMode::IntermediateDriver { index, .. } => Some(*index),
                _ => None,
            },
        }
    }
}

/// A value qualified by a row driver that builds none of the rows of
/// `drivers` would read it as a keyed lookup, which it is not, since it
/// declares no key (LOOKUP-3, ROW-2).
fn refusal(
    range: &RelationRange,
    drivers: &[RowDriver],
    owner: Owner<'_>,
    named: &intermediates::Declarations,
) -> Option<BindFinding> {
    let path = format!("{}.value", range.path());
    let unknown = || {
        BindFinding::Scalar(lookup::range_reference(
            &path,
            owner,
            &range.current().identifier,
        ))
    };
    match range.current().read {
        CurrentRead::Record { source, .. }
            if drivers.iter().any(|driver| driver.port != source) =>
        {
            Some(unknown())
        }
        CurrentRead::Contextual => Some(unknown()),
        CurrentRead::Intermediate { index, .. }
            if drivers
                .iter()
                .any(|driver| driver.intermediate == Some(index)) =>
        {
            Some(BindFinding::Scalar(crate::application_issue::unsupported(
                "intermediate_driver_range_value",
                Some(&path),
            )))
        }
        CurrentRead::Intermediate { index, .. } => named.key_required(index).map(|key| {
            BindFinding::Lookup(LookupFinding::from_diagnostic(lookup::key_required(key)))
        }),
        _ => None,
    }
}

/// A range value that reads an input's record must name the driver of every
/// row that reads the lookup (LOOKUP-9). Each refused range is reported once.
pub(super) fn admit<'a>(
    contexts: impl IntoIterator<Item = (Vec<&'a Expression>, Vec<RowDriver>)>,
    intermediates: &[Option<Intermediate>],
    named: &intermediates::Declarations,
    findings: &mut Vec<BindFinding>,
) {
    let mut seen = std::collections::BTreeSet::new();
    let mut refuse = |range: &RelationRange,
                      drivers: &[RowDriver],
                      owner: Owner<'_>,
                      findings: &mut Vec<BindFinding>| {
        if let Some(finding) = refusal(range, drivers, owner, named) {
            if seen.insert(range.path().to_string())
                && !row_intermediates::reported(findings, &finding)
            {
                findings.push(finding);
            }
        }
    };
    for (expressions, drivers) in contexts {
        for expression in expressions {
            crate::dataset::relation_predicates::visit_ranges(expression, &mut |range| {
                // A source binding's range names its variable, as binding does.
                let owner = range.variable().map_or(Owner::Unnamed, Owner::Source);
                refuse(range, &drivers, owner, findings);
            });
            let mut read = Vec::new();
            crate::dataset::relation_predicates::visit(expression, &mut |index| read.push(index));
            let mut visited = std::collections::BTreeSet::new();
            while let Some(index) = read.pop() {
                if !visited.insert(index) {
                    continue;
                }
                let Some(item) = intermediates.get(index).and_then(Option::as_ref) else {
                    continue;
                };
                let Some(range) = &item.range else {
                    continue;
                };
                refuse(
                    range,
                    &drivers,
                    Owner::Intermediate(&item.identifier),
                    findings,
                );
                if let CurrentRead::Intermediate { index, .. } = range.current().read {
                    read.push(index);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{diagnostic::ConditionCode as C, json::Value as JsonValue};

    fn schema(names: &[&str]) -> TableSchema {
        TableSchema::new(
            names
                .iter()
                .map(|&name| Column {
                    name: name.into(),
                    kind: ColumnType::Int,
                })
                .collect(),
        )
        .unwrap()
    }
    fn fields(schema: &TableSchema) -> Vec<reference_binding::Field<'_>> {
        schema
            .columns()
            .iter()
            .map(|column| reference_binding::Field {
                name: &column.name,
                column_type: Some(column.kind),
            })
            .collect()
    }

    /// The driver is the second input, so source order differs from port
    /// order, and the driver holds another field at the named column.
    #[test]
    fn a_qualified_value_keeps_its_input_port_and_admits_only_that_driver() {
        let other = schema(&["ID", "REFDAY"]);
        let driver = schema(&["ID", "DAY"]);
        let donor = schema(&["ID", "LO", "HI"]);
        let (other_fields, driver_fields, donor_fields) =
            (fields(&other), fields(&driver), fields(&donor));
        // Intermediates bind against the driver first, then the other inputs
        // in source order, each at its own record port.
        let catalog = Catalog::compile(
            &[],
            &[
                reference_binding::Dataset {
                    name: "DRIVER",
                    fields: &driver_fields,
                },
                reference_binding::Dataset {
                    name: "OTHER",
                    fields: &other_fields,
                },
                reference_binding::Dataset {
                    name: "DONOR",
                    fields: &donor_fields,
                },
            ],
        )
        .unwrap();
        let secondary = [
            SecondarySource {
                name: "OTHER".into(),
                schema: other.clone(),
            },
            SecondarySource {
                name: "DONOR".into(),
                schema: donor.clone(),
            },
        ];
        let declaration = Declaration {
            value: "OTHER.REFDAY".into(),
            bare: None,
            lower: Some("LO".into()),
            upper: Some("HI".into()),
            closed: crate::expression_table::Closed::Both,
            path: "intermediates[0].between".into(),
        };
        let mut findings = Vec::new();
        let range = intermediate_range::bind(
            &declaration,
            &intermediates::Donor {
                lookup: "W",
                dataset: "DONOR",
                schema: &donor,
                kind: &|column| donor.columns().get(column).map(|column| column.kind),
                admits: &|_| true,
                spec: &crate::test_specification::lower(crate::test_specification::document(
                    Vec::new(),
                    Vec::new(),
                )),
                named: &intermediates::Declarations::default(),
                output: &donor,
            },
            &catalog,
            false,
            binder::Donors {
                named: &intermediates::Declarations::default(),
                secondary: &secondary,
                items: &[],
                inputs: binder::Inputs {
                    sources: &[],
                    schemas: &[],
                    driver: 0,
                },
            },
            &mut findings,
        )
        .unwrap()
        .unwrap();
        assert!(findings.is_empty());
        assert_eq!(
            range.current().read,
            CurrentRead::Record {
                source: 1,
                column: 1
            }
        );
        let owner = Owner::Intermediate("W");
        let named = intermediates::Declarations::default();
        let input = |port| RowDriver {
            port,
            intermediate: None,
        };
        assert!(refusal(&range, &[input(1)], owner, &named).is_none());
        let Some(BindFinding::Scalar(diagnostic)) =
            refusal(&range, &[input(1), input(0)], owner, &named)
        else {
            panic!("another driver refuses");
        };
        assert_eq!(diagnostic.code, C::LookupRangeReference);
        assert_eq!(diagnostic.spec_paths, ["intermediates[0].between.value"]);
        assert_eq!(
            diagnostic.context,
            crate::json::Map::from([
                (
                    "identifier".into(),
                    JsonValue::String("OTHER.REFDAY".into())
                ),
                ("intermediate".into(), JsonValue::String("W".into())),
            ])
        );
    }
}
