//! The schemas binding reads its inputs through (#3805): one value, built
//! three ways, so `run()` and `check()` bind through one walk.
//!
//! A schema link stores exactly its producer's output fields, typed by its
//! contract (INPUT-10, INPUT-11).
//!
//! An open input leaves undecided whether it stores a field no declaration
//! states; a finding that turns on the answer is withheld from `check()`
//! ([`BindFinding::Withheld`]). Arithmetic is the exception (D397): an
//! undeclared operand is typed `str` (INPUT-5), so `check()` reports its
//! fault (FORMULA-12) even where the input does not store the field.
use super::*;
use crate::ast::{ExprKind, JoinKey, Scope};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub(super) struct InputSchema {
    /// Each slot's name, with its kind or, where no source decides one, a
    /// layout placeholder that no check reads.
    layout: TableSchema,
    kinds: Vec<Option<ColumnType>>,
    stated: Vec<bool>,
    /// Whether the slots are every field the input stores.
    closed: bool,
}

impl InputSchema {
    pub(super) fn exact(schema: &TableSchema) -> Self {
        let width = schema.columns().len();
        Self {
            layout: schema.clone(),
            kinds: schema
                .columns()
                .iter()
                .map(|column| Some(column.kind))
                .collect(),
            stated: vec![true; width],
            closed: true,
        }
    }
    /// The slots `fields` names, each `(name, kind, stated)`, in order.
    pub(super) fn new(
        fields: Vec<(String, Option<ColumnType>, bool)>,
        closed: bool,
    ) -> Result<Self, BindError> {
        let layout = TableSchema::new(
            fields
                .iter()
                .map(|(name, kind, _)| Column {
                    name: name.clone(),
                    kind: kind.unwrap_or(ColumnType::Str),
                })
                .collect(),
        )
        .map_err(|_| BindError::Internal)?;
        Ok(Self {
            layout,
            kinds: fields.iter().map(|&(_, kind, _)| kind).collect(),
            stated: fields.iter().map(|&(_, _, stated)| stated).collect(),
            closed,
        })
    }
    /// A slot's kind is [`Self::kind`]'s, never this layout's.
    pub(super) fn layout(&self) -> &TableSchema {
        &self.layout
    }
    pub(super) fn kind(&self, column: usize) -> Option<ColumnType> {
        self.kinds.get(column).copied().flatten()
    }
    pub(super) fn kinds(&self) -> &[Option<ColumnType>] {
        &self.kinds
    }
    pub(super) fn position(&self, field: &str) -> Option<usize> {
        self.layout
            .columns()
            .iter()
            .position(|column| column.name == field)
    }
    /// Whether the input stores `field`: a slot a declaration states does,
    /// and an absent field of a closed input does not. `None` for anything
    /// else.
    pub(super) fn stores(&self, field: &str) -> Option<bool> {
        match self.position(field) {
            Some(column) if self.stated[column] => Some(true),
            None if self.closed => Some(false),
            _ => None,
        }
    }
    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.layout
            .columns()
            .iter()
            .map(|column| column.name.as_str())
    }
    pub(super) fn fields(&self) -> Vec<reference_binding::Field<'_>> {
        self.layout
            .columns()
            .iter()
            .zip(&self.kinds)
            .map(|(column, &kind)| reference_binding::Field {
                name: &column.name,
                column_type: kind,
            })
            .collect()
    }
}

#[derive(Clone, Debug)]
pub(super) struct InputSchemas(Vec<InputSchema>);

impl InputSchemas {
    pub(super) fn captured(schemas: &[&TableSchema]) -> Self {
        Self(
            schemas
                .iter()
                .map(|schema| InputSchema::exact(schema))
                .collect(),
        )
    }
    pub(super) fn declared(prepared: &PreparedSpecification) -> Result<Self, BindError> {
        Self::from_declarations(prepared, true)
    }
    /// The declared schemas, with the one `stored` holds in place of each
    /// input whose stored fields were read. A schema past the last input, or
    /// a missing one, stands for nothing read.
    pub(super) fn read(
        prepared: &PreparedSpecification,
        stored: &[Option<&TableSchema>],
    ) -> Result<Self, BindError> {
        let mut schemas = Self::declared(prepared)?;
        for (schema, stored) in schemas.0.iter_mut().zip(stored) {
            if let Some(stored) = stored {
                *schema = InputSchema::exact(stored);
            }
        }
        Ok(schemas)
    }
    /// These schemas as they would be if the specification also read each
    /// `(relation, field)` of `reads`: an open input takes such a field as it
    /// takes any other that is read.
    pub(super) fn reading(
        &self,
        prepared: &PreparedSpecification,
        reads: &[(&str, &str)],
    ) -> Result<Self, BindError> {
        let mut extra = BTreeMap::<&str, BTreeSet<&str>>::new();
        for &(relation, field) in reads {
            if let Some((input, derived)) = reaches(prepared.tree.spec(), relation) {
                if !derived.contains(&field) {
                    extra.entry(input).or_default().insert(field);
                }
            }
        }
        self.0
            .iter()
            .zip(&prepared.sources)
            .map(|(schema, source)| match extra.get(source.name.as_str()) {
                Some(fields) if !schema.closed => {
                    let held = schema.names().zip(schema.kinds.iter().zip(&schema.stated));
                    let fields = held
                        .map(|(name, (&kind, &stated))| (name.to_owned(), kind, stated))
                        .chain(
                            fields
                                .iter()
                                .filter(|field| schema.position(field).is_none())
                                .map(|&field| (field.to_owned(), None, false)),
                        )
                        .collect();
                    InputSchema::new(fields, false)
                }
                _ => Ok(schema.clone()),
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }
    /// The fields of every open input, whose file alone says what it stores:
    /// those its `types` name, then those the specification reads. The
    /// ordinal is the engine's own (INPUT-3).
    pub(super) fn unverified(&self, sources: &[SourceDeclaration]) -> Vec<UnverifiedField> {
        self.0
            .iter()
            .zip(sources)
            .filter(|(schema, _)| !schema.closed)
            .flat_map(|(schema, source)| {
                schema
                    .names()
                    .filter(|field| source.ordinal.as_deref() != Some(*field))
                    .map(|field| UnverifiedField {
                        dataset: Some(source.name.clone()),
                        field: field.to_owned(),
                    })
            })
            .collect()
    }
    /// The inputs whose stored fields no declaration decides, by position.
    pub(super) fn open(&self) -> impl Iterator<Item = usize> + '_ {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, schema)| !schema.closed)
            .map(|(index, _)| index)
    }
    /// The declared schemas without the `str` that INPUT-5 gives an
    /// undeclared field of a delimited input once it is read.
    pub(super) fn written(prepared: &PreparedSpecification) -> Result<Self, BindError> {
        Self::from_declarations(prepared, false)
    }
    fn from_declarations(prepared: &PreparedSpecification, read: bool) -> Result<Self, BindError> {
        let spec = prepared.tree.spec();
        let odm_items = odm_items(spec);
        prepared
            .sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let input = spec
                    .inputs
                    .iter()
                    .find(|input| input.name.name == source.name)
                    .ok_or(BindError::Internal)?;
                // INPUT-5 types an undeclared field of a delimited input
                // `str`; any other undeclared field has no type until read
                // (EXPR-14).
                let undeclared = (read && input.source.profile == Some(ast::Profile::Csv))
                    .then_some(ColumnType::Str);
                let interpretation = prepared
                    .source_interpretation(index)
                    .ok_or(BindError::Internal)?;
                let stored = match prepared.source_contract(index) {
                    Some(contract) => Some(
                        contract
                            .fields()
                            .iter()
                            .map(|field| (field.name.clone(), Some(field.kind)))
                            .collect::<Vec<_>>(),
                    ),
                    None => source.stored_fields(interpretation),
                };
                if let Some(stored) = stored {
                    // The ordinal is the input's own, never the producer's
                    // (INPUT-3); preflight or preparation refuses one that
                    // names a stored field (INPUT-4).
                    let ordinal = source
                        .ordinal
                        .clone()
                        .filter(|ordinal| stored.iter().all(|(field, _)| field != ordinal))
                        .map(|ordinal| (ordinal, Some(ColumnType::Int), true));
                    let fields = stored
                        .into_iter()
                        .map(|(field, kind)| (field, kind.or(undeclared), true))
                        .chain(ordinal)
                        .collect();
                    return InputSchema::new(fields, true);
                }
                let mut fields: Vec<(String, Option<ColumnType>, bool)> = source
                    .types
                    .iter()
                    .map(|(field, kind)| (field.clone(), Some(*kind), true))
                    .collect();
                let mut add = |field: &str, kind: Option<ColumnType>, stated: bool| {
                    if !field.is_empty() && !fields.iter().any(|(name, ..)| name == field) {
                        fields.push((field.into(), kind, stated));
                    }
                };
                if let Some(ordinal) = &source.ordinal {
                    add(ordinal, Some(ColumnType::Int), true);
                }
                for field in read_fields(spec, &source.name, &odm_items) {
                    add(&field, undeclared, false);
                }
                InputSchema::new(fields, false)
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }
    pub(super) fn schemas(&self) -> &[InputSchema] {
        &self.0
    }
}

/// The item reads of every `odm` read, whose `DATASET.ItemOID` names an
/// item, not a stored field.
fn odm_items(spec: &ast::Spec) -> BTreeSet<ExprId> {
    let mut items = BTreeSet::new();
    for site in spec.sites() {
        spec.walk(site.root, site.scope, |at, _| {
            if let ExprKind::Odm(read) = &spec.expr(at).kind {
                items.insert(read.item);
            }
            ast::Step::Continue
        });
    }
    items
}

fn reaches<'s>(spec: &'s ast::Spec, relation: &'s str) -> Option<(&'s str, Vec<&'s str>)> {
    let mut derived = Vec::new();
    let mut at = relation;
    for _ in 0..=spec.intermediates.len() {
        if spec.inputs.iter().any(|input| input.name.name == at) {
            return Some((at, derived));
        }
        let item = spec.intermediates.iter().find(|item| item.id.name == at)?;
        if item.pairs() {
            return None;
        }
        derived.extend(
            item.bindings
                .iter()
                .map(|binding| binding.name.name.as_str()),
        );
        // A pivot's listed names are fields of the selection, not of the
        // input (LOOKUP-28).
        derived.extend(
            item.pivot
                .iter()
                .flat_map(|pivot| &pivot.fields)
                .map(|field| field.name.as_str()),
        );
        at = &item.dataset.name;
    }
    None
}

/// A row template's or column's read of the input reads its records, which
/// no lookup augments. A lookup's own derivation names its derivation when
/// it derives the field anywhere in its map (LOOKUP-15). Any other lookup
/// site may read the donor record of a lookup that derives the field
/// (LOOKUP-16).
fn names_derivation(
    spec: &ast::Spec,
    owner: ast::Owner,
    scope: Scope,
    relation: &str,
    field: &str,
) -> bool {
    use ast::{Filtered, Ordered, Owner};
    match owner {
        Owner::Default { .. }
        | Owner::Override { .. }
        | Owner::Group { .. }
        | Owner::ColumnCheck { .. }
        | Owner::Filter(Filtered::Base | Filtered::Template(_) | Filtered::Output)
        | Owner::Order(Ordered::Output) => false,
        Owner::Binding { intermediate, .. } if scope == Scope::Donor(intermediate) => spec
            .intermediates
            .get(intermediate)
            .filter(|item| !item.pairs() && item.dataset.name == relation)
            .is_none_or(|item| {
                item.bindings
                    .iter()
                    .any(|binding| binding.name.name == field)
            }),
        _ => true,
    }
}

fn key_fields(key: Option<&JoinKey>) -> Vec<&str> {
    match key {
        Some(JoinKey::Columns { columns, .. }) => {
            columns.iter().map(|column| column.name.as_str()).collect()
        }
        Some(JoinKey::Pairs { pairs, .. }) => pairs
            .iter()
            .map(|(column, _)| column.name.as_str())
            .collect(),
        Some(JoinKey::FromInput | JoinKey::Every { .. }) | None => Vec::new(),
    }
}

/// Every field the specification reads from the input `input`, in the
/// order it first reads each.
fn read_fields(spec: &ast::Spec, input: &str, odm_items: &BTreeSet<ExprId>) -> Vec<String> {
    let mut fields = Vec::new();
    let mut add = |field: &str| {
        if field != "*" && !fields.iter().any(|known| known == field) {
            fields.push(field.to_owned());
        }
    };
    let stored = |relation: &str, field: &str| {
        reaches(spec, relation)
            .is_some_and(|(reached, derived)| reached == input && !derived.contains(&field))
    };
    // The fields lookups over the input derive, which a read qualified by
    // the input names in a lookup's nested key (LOOKUP-16).
    let derived = spec
        .intermediates
        .iter()
        .filter(|item| !item.pairs() && item.dataset.name == input)
        .flat_map(|item| &item.bindings)
        .map(|binding| binding.name.name.as_str())
        .collect::<BTreeSet<_>>();
    let keyed = |relation: &str| {
        spec.inputs
            .iter()
            .filter(|other| other.name.name != relation)
            .filter_map(|other| spec.input_key(&other.name.name))
            .flatten()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>()
    };
    for column in spec.input_key(input).unwrap_or_default() {
        add(&column.name);
    }
    let drivers = spec.rows.base.iter().chain(
        spec.rows
            .templates
            .iter()
            .filter_map(|template| template.driver.as_ref()),
    );
    for driver in drivers {
        for field in keyed(&driver.name) {
            if stored(&driver.name, field) {
                add(field);
            }
        }
    }
    let sites = spec.sites();
    let reads = sites
        .iter()
        .map(|site| (site, spec.reads(site.root, site.scope)))
        .collect::<Vec<_>>();
    let mut relations = BTreeMap::<ExprId, Vec<&str>>::new();
    for (_, reads) in &reads {
        for read in reads {
            if let (Scope::Relation(owner), Some(relation)) = (read.scope, read.name.owner()) {
                relations.entry(owner).or_default().push(relation);
            }
        }
    }
    let mut readers = BTreeSet::new();
    for (site, reads) in &reads {
        let donor_record = matches!(
            site.owner,
            ast::Owner::Binding { .. } | ast::Owner::Range { .. }
        );
        for read in reads {
            if odm_items.contains(&read.at) {
                continue;
            }
            let lookup = match read.scope {
                Scope::Donor(index) => spec.intermediates.get(index),
                _ => None,
            };
            match read.name.owner() {
                Some(owner) => {
                    let field = read.name.field();
                    if let Some(item) = lookup {
                        if spec.input_key(owner).is_some() && owner != item.dataset.name {
                            readers.insert(item.id.name.as_str());
                        }
                    }
                    let own = lookup.is_some_and(|item| owner == item.id.name);
                    let nested = owner == input
                        && derived.contains(field)
                        && names_derivation(spec, site.owner, read.scope, owner, field);
                    if !own && !nested && stored(owner, field) {
                        add(field);
                    }
                }
                None => {
                    let name = read.name.as_str();
                    match (read.scope, lookup) {
                        (Scope::Donor(_), Some(item)) if donor_record => {
                            if stored(&item.id.name, name) {
                                add(name);
                            }
                        }
                        (Scope::Relation(owner), _) => {
                            let read_of = relations.get(&owner).into_iter().flatten();
                            if read_of.clone().any(|relation| stored(relation, name)) {
                                add(name);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    for reader in readers {
        for field in keyed(reader) {
            if stored(reader, field) {
                add(field);
            }
        }
    }
    for site in &sites {
        spec.walk(site.root, site.scope, |at, _| {
            if let ExprKind::Aggregate(aggregate) = &spec.expr(at).kind {
                for field in key_fields(aggregate.key.as_ref()) {
                    let read_of = relations.get(&at).into_iter().flatten();
                    if read_of.clone().any(|relation| stored(relation, field)) {
                        add(field);
                    }
                }
            }
            ast::Step::Continue
        });
    }
    for item in &spec.intermediates {
        if let Some(right) = &item.inner_join {
            let sides: &[&str] = match &item.key {
                Some(JoinKey::Columns { .. }) => &[&item.dataset.name, &right.name],
                _ => &[&right.name],
            };
            for field in key_fields(item.key.as_ref()) {
                if sides.iter().any(|side| stored(side, field)) {
                    add(field);
                }
            }
            continue;
        }
        let relation = &item.id.name;
        let named = key_fields(item.key.as_ref())
            .into_iter()
            .chain(
                item.checks
                    .iter()
                    .flat_map(|check| &check.columns)
                    .map(|column| column.name.as_str()),
            )
            .chain(
                item.columns
                    .iter()
                    .flatten()
                    .map(|column| column.name.as_str()),
            )
            .chain(
                item.nearest
                    .as_ref()
                    .map(|nearest| nearest.source.name.as_str()),
            )
            .chain(
                item.pivot
                    .iter()
                    .flat_map(|pivot| [pivot.name.name.as_str(), pivot.value.name.as_str()]),
            );
        for field in named {
            if stored(relation, field) {
                add(field);
            }
        }
    }
    fields
}
