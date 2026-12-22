//! The name an unknown one most likely stands for (NAME-3): the `suggestion`
//! of an `unknown_field` finding, read from the schemas its names bound over.
//! Every finding a check or a run reports passes here once, so both suggest
//! the same name for the same finding.
use super::*;
use crate::{
    diagnostic::{ConditionCode as C, Diagnostic},
    json::Value as Json,
    nearest_name::nearest_variable,
    resolution::Declaration,
    run_report::column_field,
};

impl PreparedSpecification {
    /// Give each unknown name the known one nearest it. `stored` holds the
    /// schema of each input, in declaration order, whose stored fields were
    /// read; the declarations describe any other.
    pub fn suggest(&self, stored: &[Option<&TableSchema>], findings: &mut [Diagnostic]) {
        if findings
            .iter()
            .all(|finding| !finding.shares_condition(C::OutputUnknownReference))
        {
            return;
        }
        // Preparation built the same schemas, or refused the specification.
        if let Ok(schemas) = InputSchemas::read(self, stored) {
            self.suggest_from(&schemas, findings);
        }
    }

    /// Hold the declarations that pruning removed because nothing reads them
    /// (LAYER-11). A misspelled reference leaves the one it means unread when
    /// nothing else reads that, so a suggestion may name one.
    pub fn with_unread(mut self, unread: Vec<Declaration>) -> Self {
        self.unread = unread;
        self
    }

    pub(super) fn suggest_from(&self, schemas: &InputSchemas, findings: &mut [Diagnostic]) {
        for finding in findings {
            if !finding.shares_condition(C::OutputUnknownReference)
                || ["suggestion", "hint"]
                    .iter()
                    .any(|key| finding.context.contains_key(*key))
            {
                continue;
            }
            let Some(Json::String(name)) = finding.context.get("identifier") else {
                continue;
            };
            let suggestion = match name.split_once('.') {
                Some((relation, field)) => self.qualified(schemas, relation, field),
                None => self.unqualified(finding, name),
            };
            if let Some(suggestion) = suggestion {
                finding
                    .context
                    .insert("suggestion".into(), Json::String(suggestion));
            }
        }
    }

    fn qualified(&self, schemas: &InputSchemas, relation: &str, field: &str) -> Option<String> {
        let relations = self
            .sources
            .iter()
            .map(|source| source.name.as_str())
            .chain(
                self.tree
                    .spec()
                    .intermediates
                    .iter()
                    .map(|item| item.id.name.as_str()),
            )
            .chain(
                self.unread
                    .iter()
                    .filter_map(|declaration| match declaration {
                        Declaration::Input(name) | Declaration::Intermediate(name) => {
                            Some(name.as_str())
                        }
                        Declaration::Column(_) | Declaration::RowDerivation { .. } => None,
                    }),
            )
            .collect::<Vec<_>>();
        if relations.contains(&relation) {
            let (fields, _) = self.fields_of(schemas, relation);
            let field = nearest_variable(field, fields.iter().map(String::as_str))?;
            return Some(format!("{relation}.{field}"));
        }
        let relation = nearest_variable(relation, relations)?;
        // The name suggested must be known whole, unless no source says which
        // fields the relation holds.
        let (fields, whole) = self.fields_of(schemas, relation);
        (!whole || fields.iter().any(|known| known == field)).then(|| format!("{relation}.{field}"))
    }

    /// The fields a name qualified by `relation` may read, and whether they
    /// are all it may read: an input's, or those an intermediate exposes of
    /// what it reads and derives.
    fn fields_of(&self, schemas: &InputSchemas, relation: &str) -> (Vec<String>, bool) {
        let intermediates = &self.tree.spec().intermediates;
        let mut read = Vec::new();
        let mut at = relation;
        // A chain that names one of its own again is refused elsewhere.
        while let Some(item) = intermediates
            .iter()
            .find(|item| item.id.name == at)
            .filter(|_| read.len() < intermediates.len())
        {
            read.push(item);
            if item.pairs() {
                break;
            }
            at = &item.dataset.name;
        }
        let stored = self
            .sources
            .iter()
            .position(|source| source.name == at)
            .and_then(|index| schemas.schemas().get(index));
        let stored = match stored {
            Some(schema) => (schema.names().map(str::to_owned).collect(), schema.closed()),
            None => (Vec::new(), false),
        };
        read.into_iter().rev().fold(stored, exposed)
    }

    /// A bare name is an output column wherever the rule that refuses it says
    /// so; a filter, an order and a lookup's own fields read their records
    /// instead. A column never stands for a name its own derivation reads.
    fn unqualified(&self, finding: &Diagnostic, name: &str) -> Option<String> {
        if !matches!(
            finding.code,
            C::OutputUnknownReference
                | C::SourceUnknownReference
                | C::PredicateUnknownField
                | C::NumericUnknownField
                | C::VerificationUnknownReference
                | C::VerificationDeclaredColumnUnknown
        ) {
            return None;
        }
        let path = finding.spec_paths.first()?;
        // A column may take the name of a field, such as `filter`, so only
        // what follows the column's name says where in it the name is read.
        let (own, field) = match column_field(path) {
            Some((column, field)) => (Some(column), field),
            None => (None, path.as_str()),
        };
        let check = field.trim_start_matches('.').starts_with("verifications");
        if path.starts_with("intermediates.")
            || !check
                && [".aggregate", ".filter", ".order_by"]
                    .iter()
                    .any(|segment| field.contains(segment))
        {
            return None;
        }
        let own = own.filter(|_| !check);
        nearest_variable(
            name,
            self.output
                .columns()
                .iter()
                .map(|column| column.name.as_str())
                .chain(
                    self.unread
                        .iter()
                        .filter_map(|declaration| match declaration {
                            Declaration::Column(name) => Some(name.as_str()),
                            _ => None,
                        }),
                )
                .filter(|column| Some(*column) != own),
        )
        .map(str::to_owned)
    }
}

/// The fields `item` exposes of the `(fields, whole)` its dataset holds, and
/// whether they are all it exposes: a `pivot` its listed names alone
/// (LOOKUP-28), a pair or counted relation its derivations alone (LOOKUP-27,
/// LOOKUP-29), and any other those of its dataset and its derivations, each
/// within a declared `columns` list (LOOKUP-11).
fn exposed(
    (mut fields, mut whole): (Vec<String>, bool),
    item: &crate::ast::Intermediate,
) -> (Vec<String>, bool) {
    if let Some(pivot) = &item.pivot {
        let listed = pivot.fields.iter().map(|field| field.name.clone());
        return (listed.collect(), true);
    }
    if item.pairs() {
        (fields, whole) = (Vec::new(), true);
    }
    fields.extend(
        item.bindings
            .iter()
            .map(|binding| binding.name.name.clone()),
    );
    if let Some(columns) = &item.columns {
        let listed = columns.iter().map(|column| &column.name);
        // A listed field of a dataset whose fields are not known is taken on
        // trust, as the check takes it.
        fields = listed
            .filter(|name| !whole || fields.contains(name))
            .cloned()
            .collect();
        whole = true;
    }
    (fields, whole)
}
