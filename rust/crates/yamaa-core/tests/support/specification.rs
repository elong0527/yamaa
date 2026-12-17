//! A 1.0 specification prepared from an authored tree as the 1.0 front end
//! lowers it (#3030 D76).
use super::document::Tree;
use yamaa_core::{
    domain::{self, CheckedSpecification},
    front_end::v1::spec as front_end,
    producer_contract::Links,
    project_domain::{self, CheckedOwnedProject, RejectedOwnedProject},
    project_environment::ExecutionEnvironment,
    schema::Document,
    specification::{PrepareError, PreparedSpecification},
};

/// The header fields a 1.0 specification starts with (D4).
pub fn header() -> Vec<(&'static str, Tree)> {
    vec![("yamaa", Tree::text("1.0")), ("type", Tree::text("spec"))]
}

/// Without a project file, each binding only a project supplies fails
/// validation (CT-13).
pub fn prepare(document: &Document) -> Result<PreparedSpecification, PrepareError> {
    prepare_linked(document, None, Links::default())
}

pub fn prepare_in(
    document: &Document,
    environment: &ExecutionEnvironment,
) -> Result<PreparedSpecification, PrepareError> {
    prepare_linked(document, Some(environment), Links::default())
}

pub fn prepare_linked(
    document: &Document,
    environment: Option<&ExecutionEnvironment>,
    links: Links<'_>,
) -> Result<PreparedSpecification, PrepareError> {
    let tree = front_end::lower(document, None).into_spec();
    PreparedSpecification::prepare_tree_linked(tree, document, environment, links)
}

pub fn check(
    document: &Document,
    environment: Option<&ExecutionEnvironment>,
) -> Result<CheckedSpecification, PrepareError> {
    let tree = front_end::lower(document, None).into_spec();
    domain::check_tree_linked(tree, document, environment, Links::default())
}

pub fn check_owned(
    document: &Document,
    environment: ExecutionEnvironment,
) -> Result<CheckedOwnedProject, Box<RejectedOwnedProject>> {
    let tree = front_end::lower(document, None).into_spec();
    project_domain::check_owned_tree_linked(tree, document, environment, Links::default())
}
