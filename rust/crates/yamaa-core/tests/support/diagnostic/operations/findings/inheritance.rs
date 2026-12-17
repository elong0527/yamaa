//! The inheritance refusals of a layered specification (LAYER-2, LAYER-3,
//! LAYER-4, LAYER-10) and its composed columns' unknown references and
//! dependency cycles (COLUMN-5, COLUMN-6).
use super::text;
use crate::support::diagnostic::json::Json;
use yamaa_core::{
    diagnostic::{inheritance_dependency_diagnostics, Diagnostic, InheritanceFinding as Finding},
    inheritance::Named,
    resolution::Issue,
};

pub(super) fn run(operation: &str, input: &Json) -> Option<Vec<Diagnostic>> {
    Some(match operation {
        "inheritance_finding" => vec![inheritance_finding(input)],
        "inherited_dependencies" => inherited_dependencies(input),
        _ => return None,
    })
}

fn inheritance_finding(input: &Json) -> Diagnostic {
    let field = |key| text(input, key);
    let cycle;
    let finding = match field("finding") {
        "invalid_parent" => {
            input.closed(&["finding", "declaring", "path"]);
            Finding::InvalidParent {
                declaring: field("declaring"),
                path: field("path"),
            }
        }
        "parent_unavailable" => {
            input.closed(&["finding", "declaring", "path"]);
            Finding::ParentUnavailable {
                declaring: field("declaring"),
                path: field("path"),
            }
        }
        "parent_on_another_share" => {
            input.closed(&["finding", "source", "path", "parent_root", "entry_root"]);
            Finding::ParentOnAnotherShare {
                source: field("source"),
                path: field("path"),
                parent_root: field("parent_root"),
                entry_root: field("entry_root"),
            }
        }
        "cycle" => {
            input.closed(&["finding", "path", "returns_to_entry", "named"]);
            cycle = input
                .field("path")
                .items()
                .iter()
                .map(|layer| layer.text().to_owned())
                .collect::<Vec<_>>();
            Finding::Cycle {
                path: &cycle,
                returns_to_entry: input.field("returns_to_entry").boolean(),
                named: match input.field("named") {
                    Json::String(named) if named == "entry" => Named::Entry,
                    Json::String(named) if named == "parent" => Named::Parent,
                    named => match named.members() {
                        [(name, index)] if name == "include" => Named::Include(index.integer()),
                        other => panic!("no naming field {other:?}"),
                    },
                },
            }
        }
        "repeated" => {
            input.closed(&["finding", "declaring", "index", "path", "layer"]);
            Finding::Repeated {
                declaring: field("declaring"),
                index: input.field("index").integer(),
                path: field("path"),
                layer: field("layer"),
            }
        }
        "fragment" => {
            input.closed(&["finding", "source", "entry", "field"]);
            Finding::Fragment {
                source: field("source"),
                entry: field("entry"),
                field: field("field"),
            }
        }
        "not_fragment" => {
            input.closed(&["finding", "field", "value"]);
            Finding::NotFragment {
                field: field("field"),
                value: field("value"),
            }
        }
        other => panic!("no inheritance finding {other:?}"),
    };
    finding.diagnostic().expect("a complete context")
}

fn inherited_dependencies(input: &Json) -> Vec<Diagnostic> {
    let texts = |json: &Json| json.items().iter().map(|item| item.text().into()).collect();
    let issues = input
        .closed(&["issues"])
        .field("issues")
        .items()
        .iter()
        .map(|issue| match issue.members() {
            [(kind, facts)] if kind == "unknown" => {
                let facts = facts.closed(&["column", "dependency"]);
                Issue::Unknown {
                    column: text(facts, "column").into(),
                    dependency: text(facts, "dependency").into(),
                }
            }
            [(kind, facts)] if kind == "cycle" => {
                let facts = facts.closed(&["cycle", "paths"]);
                Issue::Cycle {
                    cycle: texts(facts.field("cycle")),
                    paths: texts(facts.field("paths")),
                }
            }
            other => panic!("no dependency issue {other:?}"),
        })
        .collect::<Vec<_>>();
    inheritance_dependency_diagnostics(&issues)
}
