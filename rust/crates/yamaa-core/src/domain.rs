use crate::decoder::Decoder;
use crate::resolver::Resolver;
use crate::specification::{PrepareError, PreparedSpecification};
use crate::specification_run::{self, CapturedAttempt};

/// Each build has fresh observations and executes again, including cached reads.
#[derive(Debug)]
pub struct CheckedSpecification {
    compiled: PreparedSpecification,
}

pub type BuildResult<C, D, T> = Result<CapturedAttempt<C, D, T>, PrepareError>;

/// Links supply output contracts only; no producer is compiled, activated or
/// executed.
pub fn check_tree_linked(
    tree: crate::ast::Spec,
    document: &crate::schema::Document,
    environment: Option<&crate::project_environment::ExecutionEnvironment>,
    links: crate::producer_contract::Links<'_>,
) -> Result<CheckedSpecification, PrepareError> {
    Ok(CheckedSpecification {
        compiled: PreparedSpecification::prepare_tree_linked(tree, document, environment, links)?,
    })
}

impl CheckedSpecification {
    /// Metadata admission precedes every source inspection, capture and decode.
    pub fn build_into<P: Resolver, D: Decoder>(
        &self,
        port: &mut P,
        decoder: &mut D,
        functions: &mut dyn crate::function_invocation::FunctionPort<
            Error = <D::Table as crate::table::TableAccess>::Error,
        >,
        attempt: &mut CapturedAttempt<P::Error, D::Error, D::Table>,
        scope: crate::application_observer::Scope<'_>,
    ) {
        specification_run::execute_into(&self.compiled, port, decoder, functions, attempt, scope);
    }

    pub fn compiled(&self) -> &PreparedSpecification {
        &self.compiled
    }
    /// See [`PreparedSpecification::with_unread`].
    pub fn with_unread(mut self, unread: Vec<crate::resolution::Declaration>) -> Self {
        self.compiled = self.compiled.with_unread(unread);
        self
    }
    /// Build still defers these findings to their ordered execution checkpoints.
    pub fn check_diagnostics(&self) -> std::vec::Vec<crate::diagnostic::Diagnostic> {
        self.compiled.check_declaration_diagnostics()
    }

    pub fn verification_declaration_diagnostics(
        &self,
    ) -> std::vec::Vec<crate::diagnostic::Diagnostic> {
        self.compiled.verification_declaration_diagnostics()
    }
}
