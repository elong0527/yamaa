//! Per-template phase sets (#2754): which columns each row template
//! completes in the row phase, before its filter runs. The column phase
//! completes every other column for that template's rows.
//!
//! A default is row local unless it holds an aggregate or a window, as the
//! whole expression or as a `case` result, reads a SELF lookup or reads a
//! column that is not row local (SPEC-6); a template cannot replace a default
//! that is not row local.

use super::{PreflightFinding, PrepareError};
use crate::ast::{ExprId, ExprKind, JoinKey, Read, Scope, Spec, Step, Template};
use crate::expression_table::Verb;
use std::collections::{BTreeMap, BTreeSet};

/// Why a default cannot complete in the row phase (SPEC-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NotRowLocal {
    Aggregate,
    Window,
    SelfIntermediate,
}

impl NotRowLocal {
    fn name(self) -> &'static str {
        match self {
            Self::Aggregate => Verb::Aggregate.name(),
            Self::Window => "window",
            Self::SelfIntermediate => "self_intermediate",
        }
    }
}

/// `driver` drives a template that names none.
pub(super) fn row_phases(spec: &Spec, driver: &str) -> Result<Vec<Vec<usize>>, PrepareError> {
    let phases = Phases { spec, driver };
    let count = spec.columns.len();
    let defaults = (0..count)
        .map(|column| {
            phases
                .default(column)
                .map(|root| (phases.not_row_local(root), phases.needs(root)))
        })
        .collect::<Vec<_>>();
    let mut reason = defaults
        .iter()
        .map(|default| default.as_ref().and_then(|(reason, _)| *reason))
        .collect::<Vec<_>>();
    loop {
        let mut changed = false;
        for (column, default) in defaults.iter().enumerate() {
            let Some((_, needs)) = default else { continue };
            if reason[column].is_none() {
                if let Some(&read) = needs.iter().find(|&&read| reason[read].is_some()) {
                    reason[column] = reason[read];
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let needs = |column: usize| defaults[column].iter().flat_map(|(_, needs)| needs);
    let shared = phases.shared();
    let keys = phases.key_needs();
    let mut refused: BTreeMap<usize, (NotRowLocal, Vec<String>)> = BTreeMap::new();
    let mut result = Vec::with_capacity(spec.rows.templates.len());
    for (index, template) in spec.rows.templates.iter().enumerate() {
        let mut selected = vec![false; count];
        let mut pending = Vec::new();
        let mut seed = |column: usize, pending: &mut Vec<usize>| {
            if reason[column].is_none() && !selected[column] {
                selected[column] = true;
                pending.push(column);
            }
        };
        for &column in shared
            .iter()
            .chain(&phases.filter_needs(template))
            .chain(&keys[index])
        {
            seed(column, &mut pending);
        }
        for (name, derivation) in &template.overrides {
            let column = phases.column(&name.name).ok_or(PrepareError::Internal)?;
            match reason[column] {
                Some(reason) => refused
                    .entry(column)
                    .or_insert_with(|| (reason, Vec::new()))
                    .1
                    .push(template.id.name.clone()),
                None => seed(column, &mut pending),
            }
            for read in phases.needs(derivation.expr) {
                seed(read, &mut pending);
            }
        }
        while let Some(column) = pending.pop() {
            for &read in needs(column) {
                seed(read, &mut pending);
            }
        }
        result.push((0..count).filter(|&column| selected[column]).collect());
    }
    if !refused.is_empty() {
        return Err(PrepareError::Invalid(
            refused
                .into_iter()
                .map(
                    |(column, (reason, rows))| PreflightFinding::DuplicateRowDefault {
                        column: spec.columns[column].name.name.clone(),
                        rows,
                        not_row_local: reason.name().into(),
                    },
                )
                .collect(),
        ));
    }
    Ok(result)
}

struct Phases<'a> {
    spec: &'a Spec,
    driver: &'a str,
}

impl<'a> Phases<'a> {
    fn column(&self, name: &str) -> Option<usize> {
        self.spec
            .columns
            .iter()
            .position(|column| column.name.name == name)
    }

    fn output(&self, name: &str) -> Option<usize> {
        (!name.contains('.')).then(|| self.column(name)).flatten()
    }

    fn default(&self, column: usize) -> Option<ExprId> {
        self.spec.columns[column]
            .derivation
            .as_ref()
            .map(|derivation| derivation.expr)
    }

    fn lookup(&self, owner: &str) -> Option<usize> {
        self.spec
            .intermediates
            .iter()
            .position(|item| item.id.name == owner)
    }

    fn is_self(&self, owner: &str) -> bool {
        self.lookup(owner)
            .is_some_and(|index| self.spec.intermediates[index].dataset.name == "SELF")
    }

    fn is_input(&self, owner: &str) -> bool {
        self.spec
            .inputs
            .iter()
            .any(|input| input.name.name == owner)
    }

    fn driver(&self, template: &'a Template) -> &'a str {
        template
            .driver
            .as_ref()
            .map_or(self.driver, |driver| driver.name.as_str())
    }

    /// Every name `root` reads, in every scope but that of an aggregate's
    /// own bindings.
    fn all_reads(&self, root: ExprId, scope: Scope) -> Vec<Read> {
        self.spec
            .reads(root, scope)
            .into_iter()
            .filter(|read| !matches!(read.scope, Scope::Local(_)))
            .collect()
    }

    /// The names `root` reads for the current row, except an ODM item, which
    /// names its dataset (NAME-7).
    fn row_reads(&self, root: ExprId) -> Vec<&'a str> {
        let spec = self.spec;
        let mut names = Vec::new();
        let mut items = BTreeSet::new();
        spec.walk(root, Scope::Row, |at, scope| {
            match &spec.expr(at).kind {
                ExprKind::Ref(name) if scope == Scope::Row && !items.contains(&at) => {
                    names.push(name.as_str());
                }
                ExprKind::Odm(read) => {
                    items.insert(read.item);
                }
                ExprKind::Aggregate(aggregate) if scope == Scope::Row => {
                    if let Some(JoinKey::Columns { columns, .. }) = &aggregate.key {
                        names.extend(columns.iter().map(|column| column.name.as_str()));
                    }
                }
                _ => {}
            }
            Step::Continue
        });
        names
    }

    /// The columns the lookup at `index` matches the current row on
    /// (LOOKUP-25). A lookup already followed is not followed again; binding
    /// reports such a cycle.
    fn matches(&self, index: usize, followed: &mut Vec<usize>, out: &mut Vec<usize>) {
        if followed.contains(&index) {
            return;
        }
        followed.push(index);
        let item = &self.spec.intermediates[index];
        match &item.key {
            Some(JoinKey::Columns { columns, .. }) => {
                out.extend(
                    columns
                        .iter()
                        .filter_map(|column| self.output(&column.name)),
                );
            }
            Some(JoinKey::Pairs { .. } | JoinKey::FromInput | JoinKey::Every { .. }) => {}
            None => {
                out.extend(
                    self.spec
                        .keys
                        .iter()
                        .filter_map(|key| self.output(&key.name)),
                );
            }
        }
        // The key pairs' match values and a nearest selection's reference,
        // which is read as a match value is (LOOKUP-26).
        for value in item.match_values() {
            out.extend(
                self.row_reads(value)
                    .into_iter()
                    .filter_map(|name| self.output(name)),
            );
        }
        if let Some(between) = &item.between {
            if let ExprKind::Ref(name) = &self.spec.expr(between.value).kind {
                match name.owner() {
                    Some(owner) => {
                        if let Some(next) = self.lookup(owner) {
                            self.matches(next, followed, out);
                        }
                    }
                    None => out.extend(self.output(name.as_str())),
                }
            }
        }
    }

    /// The columns `root` needs before it completes in the row phase. A
    /// structured source's range value is one of its reads wherever the
    /// source is written (SPEC-6).
    fn needs(&self, root: ExprId) -> Vec<usize> {
        let mut needs = Vec::new();
        for read in self.all_reads(root, Scope::Row) {
            if let Some(index) = read.name.owner().and_then(|owner| self.lookup(owner)) {
                self.matches(index, &mut Vec::new(), &mut needs);
            }
        }
        needs.extend(
            self.row_reads(root)
                .into_iter()
                .filter_map(|name| self.output(name)),
        );
        needs
    }

    fn not_row_local(&self, root: ExprId) -> Option<NotRowLocal> {
        if self.holds(root, |kind| matches!(kind, ExprKind::Aggregate(_))) {
            return Some(NotRowLocal::Aggregate);
        }
        if self.holds(root, |kind| matches!(kind, ExprKind::Window(_))) {
            return Some(NotRowLocal::Window);
        }
        self.all_reads(root, Scope::Row)
            .iter()
            .any(|read| read.name.owner().is_some_and(|owner| self.is_self(owner)))
            .then_some(NotRowLocal::SelfIntermediate)
    }

    /// Outside an aggregate's own key values, a case result is the only place
    /// where one operation nests in another (EXPR-3).
    fn holds(&self, e: ExprId, operation: fn(&ExprKind) -> bool) -> bool {
        let kind = &self.spec.expr(e).kind;
        operation(kind)
            || matches!(kind, ExprKind::Case(arms)
                if arms.iter().any(|arm| self.holds(arm.result, operation)))
    }

    /// The defaults that read ODM items own each template's item scope and
    /// row identity.
    fn shared(&self) -> Vec<usize> {
        let mut shared = self.donor_fields();
        for column in 0..self.spec.columns.len() {
            if self
                .default(column)
                .is_some_and(|root| super::checks::odm::reads_odm(self.spec, root))
            {
                shared.insert(column);
            }
        }
        shared.extend(self.grouped_driver_reads());
        shared.into_iter().collect()
    }

    fn donor_fields(&self) -> BTreeSet<usize> {
        let spec = self.spec;
        let mut fields = BTreeSet::new();
        for (index, item) in spec.intermediates.iter().enumerate() {
            if item.dataset.name != "SELF" {
                continue;
            }
            let mut register = |name: &str| fields.extend(self.column(name));
            match &item.key {
                Some(JoinKey::Columns { columns, .. }) => {
                    columns.iter().for_each(|column| register(&column.name));
                }
                Some(JoinKey::Pairs { pairs, .. }) => {
                    pairs.iter().for_each(|(column, _)| register(&column.name));
                }
                _ => {}
            }
            let roots = item
                .order_by
                .iter()
                .map(|term| term.variable)
                .chain(item.filter)
                .chain(item.bindings.iter().map(|binding| binding.derivation.expr));
            for root in roots {
                for read in self.all_reads(root, Scope::Donor(index)) {
                    match read.name.as_str().split_once('.') {
                        None => register(read.name.as_str()),
                        Some(("SELF", field)) => register(field),
                        Some(_) => {}
                    }
                }
            }
            if let Some(between) = &item.between {
                for bound in [between.lower, between.upper].into_iter().flatten() {
                    if let ExprKind::Ref(name) = &spec.expr(bound).kind {
                        register(name.as_str());
                    }
                }
            }
            item.columns
                .iter()
                .flatten()
                .chain(item.nearest.iter().map(|nearest| &nearest.source))
                .chain(item.checks.iter().flat_map(|check| &check.columns))
                .for_each(|column| register(&column.name));
        }
        let derivations =
            spec.columns
                .iter()
                .filter_map(|column| column.derivation.as_ref())
                .chain(spec.rows.templates.iter().flat_map(|template| {
                    template.overrides.iter().map(|(_, derivation)| derivation)
                }));
        for derivation in derivations {
            for read in self.all_reads(derivation.expr, Scope::Row) {
                if let Some((owner, field)) = read.name.as_str().split_once('.') {
                    if self.is_self(owner) {
                        fields.extend(self.column(field));
                    }
                }
            }
        }
        fields
    }

    /// The defaults that read the driver of a grouped template and no
    /// lookup: their source reads cannot complete in the column phase under a
    /// grouped context they cannot admit. A default that reads a lookup stays
    /// with the templates that need it (LOOKUP-12).
    fn grouped_driver_reads(&self) -> Vec<usize> {
        let grouped = self
            .spec
            .rows
            .templates
            .iter()
            .filter(|template| template.group_by.is_some())
            .map(|template| self.driver(template))
            .collect::<BTreeSet<_>>();
        if grouped.is_empty() {
            return Vec::new();
        }
        (0..self.spec.columns.len())
            .filter(|&column| {
                let Some(root) = self.default(column) else {
                    return false;
                };
                let column_phase = match &self.spec.expr(root).kind {
                    ExprKind::Window(_) | ExprKind::Aggregate(_) => true,
                    ExprKind::Scalar { op, .. } => op.stays_in_column_phase(),
                    _ => false,
                };
                if column_phase {
                    return false;
                }
                let owners = self
                    .row_reads(root)
                    .into_iter()
                    .filter_map(|name| name.split_once('.').map(|(owner, _)| owner))
                    .collect::<Vec<_>>();
                !owners.iter().any(|owner| self.lookup(owner).is_some())
                    && owners.iter().any(|owner| grouped.contains(owner))
            })
            .collect()
    }

    fn filter_needs(&self, template: &Template) -> Vec<usize> {
        let Some(filter) = template.filter else {
            return Vec::new();
        };
        let mut needs = Vec::new();
        for name in self.row_reads(filter) {
            if template.group_by.is_none() {
                if let Some(index) = name
                    .split_once('.')
                    .and_then(|(owner, _)| self.lookup(owner))
                {
                    self.matches(index, &mut Vec::new(), &mut needs);
                }
            }
            if let Some(column) = self.output(name) {
                if self.default(column).is_some() {
                    needs.push(column);
                }
            }
        }
        needs
    }

    /// A key whose default reads a lookup joins only the templates that need
    /// keys, so that a candidate another template's filter suppresses never
    /// reads that lookup (LOOKUP-12).
    fn key_needs(&self) -> Vec<Vec<usize>> {
        let templates = &self.spec.rows.templates;
        let needing = templates
            .iter()
            .map(|template| {
                let driver = self.driver(template);
                template
                    .filter
                    .into_iter()
                    .chain(
                        template
                            .overrides
                            .iter()
                            .map(|(_, derivation)| derivation.expr),
                    )
                    .flat_map(|root| self.row_reads(root))
                    .any(|name| {
                        name.split_once('.').is_some_and(|(owner, _)| {
                            owner != driver
                                && (self.lookup(owner).is_some() || self.is_input(owner))
                        })
                    })
            })
            .collect::<Vec<_>>();
        let mut keys = vec![Vec::new(); templates.len()];
        if !needing.contains(&true) {
            return keys;
        }
        for key in &self.spec.keys {
            let Some(column) = self.column(&key.name) else {
                continue;
            };
            let Some(root) = self.default(column) else {
                continue;
            };
            if matches!(self.spec.expr(root).kind, ExprKind::Window(_)) {
                continue;
            }
            let reads_lookup = self.row_reads(root).into_iter().any(|name| {
                name.split_once('.')
                    .is_some_and(|(owner, _)| self.lookup(owner).is_some())
            });
            for (template, needs) in keys.iter_mut().enumerate() {
                if needing[template] || !reads_lookup {
                    needs.push(column);
                }
            }
        }
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_document::Tree;
    use crate::test_specification::{column, derivation, document, lower, op};

    /// Columns after `ID` (read from `SRC.ID`).
    fn phases(
        columns: Vec<Tree>,
        extra: Vec<(&str, Tree)>,
    ) -> Result<Vec<Vec<usize>>, PrepareError> {
        row_phases(&lower(document(columns, extra)), "SRC")
    }
    fn literal(value: &str) -> Tree {
        derivation(constant(value))
    }
    fn compute(expr: &str) -> Tree {
        derivation(Tree::text(expr))
    }
    fn source(variable: &str) -> Tree {
        derivation(Tree::text(variable))
    }
    fn declared(name: &str) -> Tree {
        Tree::map(vec![
            ("name", Tree::text(name)),
            ("type", Tree::text("str")),
        ])
    }
    fn row(id: &str, derivations: Vec<(&str, Tree)>, fields: Vec<(&str, Tree)>) -> Tree {
        let mut row = vec![
            ("id", Tree::text(id)),
            ("derivations", Tree::map(derivations)),
        ];
        row.extend(fields);
        Tree::map(row)
    }
    fn inputs(names: &[&str]) -> Tree {
        Tree::map(
            names
                .iter()
                .map(|&name| (name, Tree::map(vec![("path", Tree::text("in.csv"))])))
                .collect(),
        )
    }

    #[test]
    fn a_row_phase_closes_over_the_defaults_it_reads() {
        // ID, A, B = A + 1, C = B * 2, D, E. The first template derives C
        // itself, and the second filters on D; neither needs E.
        let rows = Tree::list(vec![
            row(
                "first",
                vec![("ID", source("SRC.ID")), ("C", literal("c"))],
                vec![],
            ),
            row(
                "second",
                vec![("ID", source("SRC.ID"))],
                vec![("filter", Tree::text("D = 'd'"))],
            ),
        ]);
        let sets = phases(
            vec![
                column("A", "str", literal("a")),
                column("B", "str", compute("A + 1")),
                column("C", "str", compute("B * 2")),
                column("D", "str", literal("d")),
                column("E", "str", literal("e")),
            ],
            vec![("rows", rows)],
        )
        .unwrap();
        assert_eq!(sets, [vec![0, 1, 2, 3], vec![0, 4]]);
    }

    fn window() -> Tree {
        op(
            "row_number",
            Tree::map(vec![(
                "window",
                Tree::map(vec![("order_by", Tree::list(vec![Tree::text("ID")]))]),
            )]),
        )
    }
    fn sum() -> Tree {
        op("aggregate", Tree::text("SUM(SRC.ID)"))
    }
    /// Quoted text, as an expression field writes a literal (D18).
    fn constant(value: &str) -> Tree {
        Tree::text(format!("'{value}'"))
    }
    fn positive(result: Tree, fallback: Tree) -> Tree {
        op(
            "case",
            Tree::list(vec![
                Tree::map(vec![("when", Tree::text("ID > 0")), ("then", result)]),
                Tree::map(vec![("otherwise", fallback)]),
            ]),
        )
    }
    fn refused(findings: &[PreflightFinding]) -> Vec<(&str, Vec<&str>, &str)> {
        findings
            .iter()
            .map(|finding| match finding {
                PreflightFinding::DuplicateRowDefault {
                    column,
                    rows,
                    not_row_local,
                } => (
                    column.as_str(),
                    rows.iter().map(String::as_str).collect(),
                    not_row_local.as_str(),
                ),
                _ => panic!("{finding:?}"),
            })
            .collect()
    }

    #[test]
    fn a_template_cannot_replace_a_default_that_is_not_row_local() {
        let prior = Tree::map(vec![
            ("id", Tree::text("PRIOR")),
            ("dataset", Tree::text("SELF")),
            ("key", Tree::list(vec![Tree::text("ID")])),
        ]);
        let rows = Tree::list(vec![row(
            "only",
            vec![
                ("ID", source("SRC.ID")),
                ("TOTAL", literal("1")),
                ("NEXT", literal("2")),
                ("EARLIER", literal("3")),
            ],
            vec![],
        )]);
        let Err(PrepareError::Invalid(findings)) = phases(
            vec![
                column("TOTAL", "int", derivation(sum())),
                column("NUMBER", "int", derivation(window())),
                // Not row local because it reads a window.
                column("NEXT", "int", compute("NUMBER + 1")),
                column("EARLIER", "int", source("PRIOR.ID")),
            ],
            vec![("intermediates", Tree::list(vec![prior])), ("rows", rows)],
        ) else {
            panic!("refused");
        };
        assert_eq!(
            refused(&findings),
            [
                ("TOTAL", vec!["only"], "aggregate"),
                ("NEXT", vec!["only"], "window"),
                ("EARLIER", vec!["only"], "self_intermediate"),
            ]
        );
    }

    #[test]
    fn an_aggregate_in_a_case_result_is_not_row_local() {
        let rows = Tree::list(vec![
            row(
                "first",
                vec![
                    ("ID", source("SRC.ID")),
                    ("TOTAL", literal("1")),
                    ("NESTED", literal("2")),
                ],
                vec![],
            ),
            row(
                "second",
                vec![
                    ("ID", source("SRC.ID")),
                    ("TOTAL", literal("1")),
                    ("NEXT", literal("3")),
                    ("BOTH", literal("4")),
                ],
                vec![],
            ),
        ]);
        let Err(PrepareError::Invalid(findings)) = phases(
            vec![
                column("TOTAL", "int", derivation(positive(sum(), constant("0")))),
                column("NESTED", "int", derivation(otherwise(otherwise(sum())))),
                column("NEXT", "int", compute("TOTAL + 1")),
                column("BOTH", "int", derivation(positive(window(), sum()))),
            ],
            vec![("rows", rows)],
        ) else {
            panic!("refused");
        };
        // An aggregate makes its default not row local wherever a `case`
        // result holds it, as a window does (SPEC-6), and the aggregate is
        // named first when a default holds both.
        assert_eq!(
            refused(&findings),
            [
                ("TOTAL", vec!["first", "second"], "aggregate"),
                ("NESTED", vec!["first"], "aggregate"),
                ("NEXT", vec!["second"], "aggregate"),
                ("BOTH", vec!["second"], "aggregate"),
            ]
        );
    }

    #[test]
    fn a_row_phase_leaves_an_aggregate_in_a_case_result_to_the_column_phase() {
        // `reads` reads TOTAL and PLAIN in its own derivation of SHARE.
        let rows = Tree::list(vec![row(
            "reads",
            vec![
                ("ID", source("SRC.ID")),
                ("SHARE", compute("PLAIN + TOTAL")),
            ],
            vec![],
        )]);
        let sets = phases(
            vec![
                column("TOTAL", "int", derivation(positive(sum(), constant("0")))),
                column(
                    "PLAIN",
                    "int",
                    derivation(positive(constant("1"), constant("0"))),
                ),
                declared("SHARE"),
            ],
            vec![("rows", rows)],
        )
        .unwrap();
        // PLAIN completes in the row phase, while TOTAL is left to the column
        // phase: the template's read of it is a phase boundary (COLUMN-4).
        assert_eq!(sets, [vec![0, 2, 3]]);
    }

    #[test]
    fn a_key_that_reads_a_lookup_joins_only_the_templates_that_need_keys() {
        // `reads` reads the lookup LAST before its filter, so it needs the
        // output keys; `plain` reads only its own driver. SEQ reads LAST,
        // so only `reads` completes it in the row phase; K joins both.
        let lookup = Tree::map(vec![
            ("id", Tree::text("LAST")),
            ("dataset", Tree::text("SRC")),
            ("key", Tree::list(vec![Tree::text("ID")])),
        ]);
        let rows = Tree::list(vec![
            row(
                "reads",
                vec![("ID", source("DM.ID")), ("V", source("LAST.V"))],
                vec![("dataset", Tree::text("DM"))],
            ),
            row(
                "plain",
                vec![("ID", source("SRC.ID")), ("V", literal("v"))],
                vec![],
            ),
        ]);
        let sets = phases(
            vec![
                column("SEQ", "int", source("LAST.SEQ")),
                column("K", "str", literal("k")),
                declared("V"),
            ],
            vec![
                ("input", inputs(&["SRC", "DM"])),
                (
                    "keys",
                    Tree::list(vec![Tree::text("ID"), Tree::text("SEQ"), Tree::text("K")]),
                ),
                ("intermediates", Tree::list(vec![lookup])),
                ("rows", rows),
            ],
        )
        .unwrap();
        assert_eq!(sets, [vec![0, 1, 2, 3], vec![0, 2, 3]]);
    }

    #[test]
    fn odm_defaults_and_self_donor_fields_join_every_template() {
        let mapping = derivation(op(
            "mapping",
            Tree::map(vec![
                ("source", Tree::text("SRC.X")),
                (
                    "dict",
                    Tree::map(vec![("odm", Tree::text("SRC.IT.TEST.OID"))]),
                ),
            ]),
        ));
        let prior = Tree::map(vec![
            ("id", Tree::text("PRIOR")),
            ("dataset", Tree::text("SELF")),
            ("key", Tree::list(vec![Tree::text("ID")])),
            (
                "order_by",
                Tree::list(vec![Tree::map(vec![("variable", Tree::text("ORDER"))])]),
            ),
        ]);
        let rows = Tree::list(vec![
            row("first", vec![("ID", source("SRC.ID"))], vec![]),
            row("second", vec![("ID", source("SRC.ID"))], vec![]),
        ]);
        let sets = phases(
            vec![
                column("ITEM", "str", derivation(op("odm", Tree::text("SRC.IT")))),
                // Dictionary data and literal text read no ODM item.
                column("MAPPED", "str", mapping),
                column("TEXT", "str", literal("SRC.IT.TEST.OID")),
                column("ORDER", "int", literal("1")),
            ],
            vec![("intermediates", Tree::list(vec![prior])), ("rows", rows)],
        )
        .unwrap();
        assert_eq!(sets, [vec![0, 1, 4], vec![0, 1, 4]]);
    }

    fn structured(value: &str) -> Tree {
        op(
            "source",
            Tree::map(vec![
                ("variable", Tree::text("PERIODS.PERIOD")),
                (
                    "between",
                    Tree::map(vec![
                        ("value", Tree::text(value)),
                        ("lower", Tree::text("FIRST")),
                        ("upper", Tree::text("LAST")),
                    ]),
                ),
            ]),
        )
    }
    fn otherwise(result: Tree) -> Tree {
        op(
            "case",
            Tree::list(vec![Tree::map(vec![("otherwise", result)])]),
        )
    }

    #[test]
    fn a_structured_source_s_range_value_brings_its_default_into_the_row_phase() {
        let rows = Tree::list(vec![
            row(
                "own",
                vec![
                    ("ID", source("SRC.ID")),
                    ("PERIOD", derivation(structured("DAY"))),
                ],
                vec![],
            ),
            row(
                "nested",
                vec![
                    ("ID", source("SRC.ID")),
                    ("PERIOD", derivation(otherwise(structured("DAY")))),
                ],
                vec![],
            ),
        ]);
        let sets = phases(
            vec![column("DAY", "int", source("SRC.DAY")), declared("PERIOD")],
            vec![("input", inputs(&["SRC", "PERIODS"])), ("rows", rows)],
        )
        .unwrap();
        // The range value is read as any other read (SPEC-6), whether the
        // structured source is the derivation itself or a `case` branch: DAY
        // completes in the row phase of both templates.
        assert_eq!(sets, [vec![0, 1, 2], vec![0, 1, 2]]);
    }

    #[test]
    fn a_structured_source_whose_range_value_reads_a_window_is_not_row_local() {
        let rows = Tree::list(vec![row(
            "only",
            vec![
                ("ID", source("SRC.ID")),
                ("OWN", literal("1")),
                ("NESTED", literal("2")),
            ],
            vec![],
        )]);
        let Err(PrepareError::Invalid(findings)) = phases(
            vec![
                column("NUMBER", "int", derivation(window())),
                column("OWN", "int", derivation(structured("NUMBER"))),
                column("NESTED", "int", derivation(otherwise(structured("NUMBER")))),
            ],
            vec![("input", inputs(&["SRC", "PERIODS"])), ("rows", rows)],
        ) else {
            panic!("refused");
        };
        // Each default reads the window through its range value, so neither
        // is row local, and the template replaces neither (SPEC-6).
        assert_eq!(
            refused(&findings),
            [
                ("OWN", vec!["only"], "window"),
                ("NESTED", vec!["only"], "window"),
            ]
        );
    }
}
