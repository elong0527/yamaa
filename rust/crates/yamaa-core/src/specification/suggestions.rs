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
        let relations = self.relations();
        let reads = findings
            .iter()
            .filter_map(|finding| unknown(finding)?.split_once('.'))
            .collect::<Vec<_>>();
        let known = if reads.is_empty() {
            None
        } else {
            self.known(schemas, &relations, &reads)
        };
        for finding in findings {
            let Some(name) = unknown(finding) else {
                continue;
            };
            let suggestion = match name.split_once('.') {
                Some((relation, field)) => known
                    .as_ref()
                    .and_then(|known| self.qualified(known, &relations, relation, field)),
                None => self.unqualified(finding, name),
            };
            if let Some(suggestion) = suggestion {
                finding
                    .context
                    .insert("suggestion".into(), Json::String(suggestion));
            }
        }
    }

    /// Every input and intermediate the specification declares.
    fn relations(&self) -> Vec<&str> {
        let unread = self
            .unread
            .iter()
            .filter_map(|declaration| match declaration {
                Declaration::Input(name) | Declaration::Intermediate(name) => Some(name.as_str()),
                Declaration::Column(_) | Declaration::RowDerivation { .. } => None,
            });
        let intermediates = self.tree.spec().intermediates.iter();
        self.sources
            .iter()
            .map(|source| source.name.as_str())
            .chain(intermediates.map(|item| item.id.name.as_str()))
            .chain(unread)
            .collect()
    }

    /// The relations as binding binds them, with each of `reads` whose
    /// relation is unknown read from the relation nearest it. Binding alone
    /// says what a name may read, so a suggestion is one that it accepts.
    fn known(
        &self,
        schemas: &InputSchemas,
        relations: &[&str],
        reads: &[(&str, &str)],
    ) -> Option<Known> {
        let meant = reads
            .iter()
            .filter(|(relation, _)| !relations.contains(relation))
            .filter_map(|&(relation, field)| {
                Some((
                    nearest_variable(relation, relations.iter().copied())?,
                    field,
                ))
            })
            .collect::<Vec<_>>();
        let schemas = schemas.reading(self, &meant).ok()?;
        let inputs = binder::Inputs {
            sources: &self.sources,
            schemas: schemas.schemas(),
            driver: self.driver,
        };
        // A fault of an intermediate's own is reported where it is found.
        let bound = self
            .rows
            .bind_intermediates(self, inputs, &mut Vec::new())
            .ok()?;
        Some(Known { schemas, bound })
    }

    fn qualified(
        &self,
        known: &Known,
        relations: &[&str],
        relation: &str,
        field: &str,
    ) -> Option<String> {
        if relations.contains(&relation) {
            let field = nearest_variable(field, self.fields(known, relation)?)?;
            return Some(format!("{relation}.{field}"));
        }
        let relation = nearest_variable(relation, relations.iter().copied())?;
        // The name suggested must be known whole, unless the relation's
        // fields are not.
        self.fields(known, relation)
            .is_none_or(|fields| fields.contains(&field))
            .then(|| format!("{relation}.{field}"))
    }

    /// The fields a name qualified by `relation` may read: an input's, or
    /// those a bound intermediate exposes. None of an intermediate that does
    /// not bind, or that pruning removed.
    fn fields<'a>(&self, known: &'a Known, relation: &str) -> Option<Vec<&'a str>> {
        if let Some(index) = self.sources.iter().position(|item| item.name == relation) {
            return Some(known.schemas.schemas().get(index)?.names().collect());
        }
        let item = self.intermediates.position(relation)?;
        let item = known.bound.items.get(item)?.as_ref()?;
        let exposed = item.exposed(&known.bound.secondary);
        Some(exposed.map(|(_, field)| field.name.as_str()).collect())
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

/// The inputs' schemas, and the intermediates bound over them.
struct Known {
    schemas: InputSchemas,
    bound: intermediates::Bound,
}

/// The name a finding does not know, unless it already says what to write.
fn unknown(finding: &Diagnostic) -> Option<&str> {
    if !finding.shares_condition(C::OutputUnknownReference)
        || ["suggestion", "hint"]
            .iter()
            .any(|key| finding.context.contains_key(*key))
    {
        return None;
    }
    match finding.context.get("identifier") {
        Some(Json::String(name)) => Some(name),
        _ => None,
    }
}
