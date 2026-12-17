//! The compiled request a host's lazy object reuses (#2821), internal to the
//! facade: there is no public compile-once plan handle (#3030 D22, D72).
//!
//! Each run is an independent attempt in its own resource scope; nothing a
//! run captures, activates or produces is kept in the plan, so runs neither
//! see nor disturb each other.

use std::sync::Arc;

use crate::cancel::CancellationToken;
use crate::diagnostic::Report;
use crate::engine::Build;
use crate::internal::{Compiled, EngineShared};

/// A refused compilation is a plan too: [`Plan::report`] holds its
/// diagnostics, and each run returns that same failed build without any
/// resource access.
#[derive(Clone)]
pub(crate) struct Plan {
    shared: Arc<EngineShared>,
    compiled: Arc<CompiledPlan>,
}

struct CompiledPlan {
    specification: String,
    state: Compiled,
    report: Report,
}

impl Plan {
    pub(crate) fn new(shared: Arc<EngineShared>, specification: String, state: Compiled) -> Self {
        let report = match &state {
            Compiled::Ready(..) => Report {
                diagnostics: Vec::new(),
            },
            Compiled::Refused {
                issues, locator, ..
            } => Report::located(issues, locator),
        };
        Self {
            shared,
            compiled: Arc::new(CompiledPlan {
                specification,
                state,
                report,
            }),
        }
    }

    pub(crate) fn report(&self) -> &Report {
        &self.compiled.report
    }

    pub(crate) fn name(&self) -> Option<&str> {
        self.compiled.state.name()
    }

    /// This plan without the compiling engine's project functions and
    /// progress callback: a kept plan runs through the calling engine's, so
    /// holding the compiling call's host callbacks would only keep them alive.
    pub(crate) fn detached(&self) -> Plan {
        Plan {
            shared: Arc::new(EngineShared {
                resolver: self.shared.resolver.clone(),
                language: self.shared.language,
                runtime_name: self.shared.runtime_name.clone(),
                runtime_version: self.shared.runtime_version.clone(),
                functions: None,
                partitioning: self.shared.partitioning,
                progress: None,
            }),
            compiled: Arc::clone(&self.compiled),
        }
    }

    pub(crate) fn reusable_by(&self, shared: &EngineShared) -> bool {
        crate::internal::same_authority(&self.shared, shared)
            && crate::internal::unchanged(&self.compiled.state)
    }

    /// One run of this plan through an engine configured as `shared`: that
    /// engine's project functions and runtime identity, so a host call keeps
    /// its own capabilities. The caller has just verified the held files, or
    /// compiled them.
    pub(crate) fn run_through(
        &self,
        shared: &EngineShared,
        inputs: crate::internal::RunInputs,
        observed: &crate::progress::Observed<'_>,
        token: &CancellationToken,
    ) -> Build {
        crate::internal::run(
            shared,
            &self.compiled.specification,
            &self.compiled.state,
            inputs,
            observed,
            token,
        )
    }

    /// One run of this plan whose output is read as a stream (#3697).
    #[cfg(feature = "arrow")]
    pub(crate) fn stream_through(
        &self,
        shared: &EngineShared,
        observed: &crate::progress::Observed<'_>,
        token: &CancellationToken,
        rows: std::num::NonZeroUsize,
        inputs: crate::internal::RunInputs,
    ) -> (Build, Option<crate::internal::PublicBatches>) {
        crate::internal::run_streamed(
            shared,
            &self.compiled.specification,
            &self.compiled.state,
            inputs,
            observed,
            token,
            rows,
        )
    }

    /// The public schema of the output this plan builds, known before it
    /// runs; none for a refused compilation.
    #[cfg(feature = "arrow")]
    pub(crate) fn schema(&self) -> Option<arrow_schema::SchemaRef> {
        match &self.compiled.state {
            Compiled::Ready(prepared, _) => {
                yamaa_adapters::public_table::output_schema(prepared.run().compiled())
            }
            Compiled::Refused { .. } => None,
        }
    }

    /// Whether a run of this plan calls the engine's project functions
    /// (FUNC-8). Such a run activates and calls them on the calling thread.
    pub(crate) fn calls_functions(&self, shared: &EngineShared) -> bool {
        shared.functions.is_some()
            && matches!(&self.compiled.state, Compiled::Ready(prepared, _)
                if !prepared.run().compiled().called_functions().is_empty())
    }

    /// Whether a run of this plan can call its host: an engine with project
    /// functions runs a specification with a project, whose activation and
    /// derivations call them.
    #[cfg(feature = "arrow")]
    pub(crate) fn calls_host(&self, shared: &EngineShared) -> bool {
        shared.functions.is_some()
            && matches!(&self.compiled.state, Compiled::Ready(prepared, _) if prepared.run().has_project())
    }
}
