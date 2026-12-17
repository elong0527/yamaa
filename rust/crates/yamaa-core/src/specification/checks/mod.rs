//! Preflight over the typed tree (#2844, design section 3).
//!
//! `check()` and `run()` run the same checks: one that refuses a spec before
//! binding refuses it in both. What binding decides comes after, from binding
//! itself: `run()` binds the captured schemas, and `check()` the declared ones
//! (#3805).

pub(super) mod lookups;
pub(super) mod odm;
pub(super) mod root;
pub(super) mod verbs;

use super::*;
use crate::ast::{self, ExprId, ExprKind, JoinKey, Spec};

pub(in crate::specification) fn path(spec: &Spec, e: ExprId) -> String {
    spec.cite(spec.expr(e).meta)
}

pub(in crate::specification) fn render(spec: &Spec, meta: ast::Meta) -> String {
    spec.cite(meta)
}

pub(in crate::specification) fn operand(
    operands: &[ast::Operand],
    slot: ast::Slot,
) -> Option<ExprId> {
    operands
        .iter()
        .find(|operand| operand.slot == slot)
        .map(|operand| operand.expr)
}

pub(in crate::specification) fn operand_name<'s>(
    spec: &'s Spec,
    operands: &[ast::Operand],
    slot: ast::Slot,
) -> Option<&'s str> {
    operand(operands, slot).and_then(|e| name(spec, e))
}

pub(in crate::specification) fn handler(
    spec: &Spec,
    handler: Option<&ast::Constant>,
) -> Result<Option<crate::value::Value>, PrepareError> {
    handler
        .map(|handler| constant(&handler.value, &render(spec, handler.meta)))
        .transpose()
}

/// Whether the node at `meta` is written below the spec's field `field`.
pub(in crate::specification) fn under(spec: &Spec, meta: ast::Meta, field: &str) -> bool {
    let mut at = meta.path;
    while let Some(parent) = spec.paths.parent(at) {
        if spec.paths.parent(parent).is_none() {
            return matches!(spec.paths.segment(at), ast::Segment::Field(name) if *name == field);
        }
        at = parent;
    }
    false
}

/// The derivation positions at and below `root`: the only places a verb, a
/// window or an aggregate nests (EXPR-3).
pub(super) fn positions(spec: &Spec, root: ExprId) -> Vec<ExprId> {
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        found.push(e);
        if let ExprKind::Case(arms) = &spec.expr(e).kind {
            stack.extend(arms.iter().rev().map(|arm| arm.result));
        }
    }
    found
}

/// Whether an aggregate reduces the constructed output rows: neither its
/// expression nor a derive binding names a relation (LOOKUP-18).
pub(super) fn reduces_output(spec: &Spec, aggregate: &ast::Aggregate) -> bool {
    aggregate.bindings.is_empty()
        && matches!(&spec.expr(aggregate.expr).kind, ExprKind::Formula(ast::Formula {
            compiled: Ok(compiled),
            ..
        }) if !compiled.identifiers().any(|name| name.contains('.'))
            && compiled.record_relations().next().is_none())
}

pub(super) fn aggregate_key_values(spec: &Spec, root: ExprId) -> Vec<ExprId> {
    positions(spec, root)
        .into_iter()
        .filter_map(|e| match &spec.expr(e).kind {
            ExprKind::Aggregate(aggregate) => match &aggregate.key {
                Some(JoinKey::Pairs { pairs, .. }) => {
                    Some(pairs.iter().map(|&(_, value)| value).collect::<Vec<_>>())
                }
                _ => None,
            },
            _ => None,
        })
        .flatten()
        .collect()
}

/// Every key value a verb check visits besides the column and row
/// derivations, each intermediate's nearest reference included (LOOKUP-26).
pub(super) fn key_sites(spec: &Spec) -> Vec<ExprId> {
    let mut sites = Vec::new();
    for column in &spec.columns {
        if let Some(derivation) = &column.derivation {
            sites.extend(aggregate_key_values(spec, derivation.expr));
        }
    }
    for template in &spec.rows.templates {
        for (_, derivation) in &template.overrides {
            sites.extend(aggregate_key_values(spec, derivation.expr));
        }
    }
    for item in &spec.intermediates {
        sites.extend(item.match_values());
        for binding in &item.bindings {
            sites.extend(aggregate_key_values(spec, binding.derivation.expr));
        }
    }
    sites
}

pub(super) fn has_rows(spec: &Spec) -> bool {
    !spec.rows.templates.is_empty()
}

pub(super) fn default_driver(spec: &Spec) -> Option<&str> {
    spec.default_driver(|_| true)
}

/// A row template's driver: its `dataset`, or the sole declared input (ROW-1).
pub(super) fn template_driver<'a>(spec: &'a Spec, template: &'a ast::Template) -> Option<&'a str> {
    match &template.driver {
        Some(driver) => Some(&driver.name),
        None => spec.sole_input(|_| true),
    }
}

pub(super) fn name(spec: &Spec, e: ExprId) -> Option<&str> {
    match &spec.expr(e).kind {
        ExprKind::Ref(name) => Some(name.as_str()),
        _ => None,
    }
}

pub(super) fn variable(spec: &Spec, e: ExprId) -> Option<&str> {
    match &spec.expr(e).kind {
        ExprKind::Ref(name) => Some(name.as_str()),
        ExprKind::Source(source) => name(spec, source.variable),
        _ => None,
    }
}
