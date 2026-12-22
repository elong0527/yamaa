//! Each adjudicated build, including a refused compilation, returns an
//! owned [`Build`] carrying its diagnostics and evidence. `Rejected` errors
//! are reserved for refusals without a result, such as a failed
//! specification resolution.

use std::convert::Infallible;
use std::sync::Arc;

use yamaa_application::file_application::Domain;
use yamaa_application::specification_report::HostView;
use yamaa_core::host_functions::{Empty, HostFunctions, Lock};

use crate::cancel::{CancellationToken, Cancelled};
use crate::diagnostic::Locator;
use crate::engine::Build;
use crate::error::Failure;
use crate::host::functions::{
    Argument, CallError, FunctionError, FunctionHandle, FunctionIdentity, HostLanguage,
    LockContext, LockKind, ProjectFunctions, Signature,
};
use crate::host::resolver::{
    ResolverFailure, ResolverKind, ResolverOperation, ResolverReply, ResolverRequest,
    ResourceResolver,
};
use crate::progress::Observed;
use crate::scalar::{Scalar, ScalarRef};
use crate::text::Action;

pub(crate) struct ResolverBridge {
    inner: Arc<dyn ResourceResolver>,
}

impl yamaa_adapters::host_resources::Resolver for ResolverBridge {
    fn request(
        &self,
        request: yamaa_adapters::host_resources::Request<'_>,
    ) -> Result<yamaa_adapters::host_resources::Reply, yamaa_adapters::host_resources::Failure>
    {
        use yamaa_adapters::host_resources::{Kind, Operation};
        let operation = match request.operation {
            Operation::Inspect => ResolverOperation::Inspect,
            Operation::Capture => ResolverOperation::Capture,
            Operation::Target => ResolverOperation::Target,
            Operation::Stage => ResolverOperation::Stage,
            Operation::Commit => ResolverOperation::Commit,
            Operation::Abort => ResolverOperation::Abort,
        };
        let kind = match request.kind {
            Kind::Metadata => ResolverKind::Metadata,
            Kind::Input => ResolverKind::Input,
            Kind::Output => ResolverKind::Output,
        };
        self.inner
            .request(ResolverRequest {
                operation,
                kind,
                declaring: request.declaring,
                written: request.written,
                reference: request.reference,
                bytes: request.bytes,
            })
            .map(
                |reply: ResolverReply| yamaa_adapters::host_resources::Reply {
                    bytes: reply.bytes,
                    frame: reply.frame.map(crate::table::InputFrame::into_adapter),
                    ..yamaa_adapters::host_resources::Reply::reference(reply.reference)
                },
            )
            .map_err(|failure: ResolverFailure| {
                yamaa_adapters::host_resources::Failure::from_name(failure.code())
            })
    }
}

pub(crate) struct EngineShared {
    pub resolver: Option<Arc<ResolverBridge>>,
    /// None for an engine that claims no host language (#3030 section 2.10).
    pub language: Option<yamaa_core::project_function::Language>,
    pub runtime_name: String,
    pub runtime_version: String,
    pub functions: Option<Arc<dyn ProjectFunctions>>,
    pub partitioning: Option<yamaa_core::dataset::Partitioning>,
    /// The callback every operation reports its progress to (#3762).
    pub progress: Option<crate::progress::ProgressCallback>,
}

impl EngineShared {
    pub(crate) fn from_options(options: &crate::engine::EngineOptions) -> Self {
        Self {
            resolver: options
                .resolver
                .clone()
                .map(|resolver| Arc::new(ResolverBridge { inner: resolver })),
            language: options.host_language.map(HostLanguage::into_core),
            runtime_name: options.runtime_name.clone(),
            runtime_version: options.runtime_version.clone(),
            // Implementations are named per host language, so an engine that
            // claims none has no function to call: its port stays empty.
            functions: options.host_language.and(options.functions.clone()),
            partitioning: options.partitions.map(crate::engine::Partitions::into_core),
            progress: options.progress.clone(),
        }
    }

    fn identity<'a>(
        &'a self,
        example: &'a str,
        specification: &'a str,
    ) -> yamaa_application::specification_report::Identity<'a> {
        yamaa_application::specification_report::Identity {
            runtime: &self.runtime_name,
            runtime_version: &self.runtime_version,
            engine_version: crate::VERSION,
            example,
            specification,
            base_directory: ".",
        }
    }
}

pub(crate) fn resolver_bridge(
    shared: &EngineShared,
) -> Option<Arc<dyn yamaa_adapters::host_resources::Resolver>> {
    shared
        .resolver
        .clone()
        .map(|bridge| bridge as Arc<dyn yamaa_adapters::host_resources::Resolver>)
}

pub(crate) type Unread = (Vec<yamaa_core::diagnostic::Diagnostic>, Arc<Locator>);

pub(crate) fn read_project(
    shared: &EngineShared,
    project: &str,
) -> Result<yamaa_application::project_scope::Project, Unread> {
    yamaa_application::project_scope::Project::read_located(
        project,
        shared.language,
        resolver_bridge(shared),
    )
    .map_err(|(issues, locator)| (issues, Arc::new(locator)))
}

/// Capture a project file as declared, with no host language: what the
/// project declares for every host.
pub(crate) fn capture_project(
    shared: &EngineShared,
    project: &str,
) -> Result<yamaa_application::file_workflow::CapturedProject, Unread> {
    yamaa_application::file_workflow::capture_project(project, None, resolver_bridge(shared))
        .map_err(|error| {
            (
                yamaa_application::project_application::workflow_rejection(&error),
                Arc::new(yamaa_application::issue_location::workflow(&error)),
            )
        })
}

pub(crate) fn read_names(
    shared: &EngineShared,
    project: &str,
) -> Result<yamaa_application::project_scope::Names, Unread> {
    yamaa_application::project_scope::Names::read_located(
        project,
        shared.language,
        resolver_bridge(shared),
    )
    .map_err(|(issues, locator)| (issues, Arc::new(locator)))
}

impl HostFunctions for &dyn ProjectFunctions {
    type Handle = FunctionHandle;
    type Error = FunctionError;

    fn verify_lock(
        &mut self,
        language: yamaa_core::project_function::Language,
        lock: Lock<'_>,
        functions: &[yamaa_core::function_signature::ProjectFunctionIdentity],
    ) -> Result<(), FunctionError> {
        let language = match language {
            yamaa_core::project_function::Language::Python => HostLanguage::Python,
            yamaa_core::project_function::Language::R => HostLanguage::R,
        };
        let context = LockContext {
            language,
            kind: LockKind::from_core(lock.reference.kind),
            bytes: lock.bytes,
        };
        let identities: Vec<FunctionIdentity> =
            functions.iter().map(FunctionIdentity::from_core).collect();
        (**self).verify_lock(&context, &identities)
    }

    fn bind(
        &mut self,
        identity: &yamaa_core::function_signature::ProjectFunctionIdentity,
        signature: &yamaa_core::function_signature::LogicalSignature,
    ) -> Result<FunctionHandle, FunctionError> {
        (**self).bind(
            &FunctionIdentity::from_core(identity),
            &Signature::from_core(signature),
        )
    }

    fn is_interrupt(&self, error: &FunctionError) -> bool {
        (**self).is_interrupt(error)
    }

    fn invoke(
        &mut self,
        handle: &FunctionHandle,
        arguments: &[yamaa_core::function_invocation::Argument<'_>],
    ) -> Result<yamaa_core::value::Value, yamaa_core::function_invocation::HostError<FunctionError>>
    {
        let borrowed: Vec<Argument<'_>> = arguments
            .iter()
            .map(|argument| Argument {
                name: argument.name,
                value: ScalarRef::from_core(argument.value),
            })
            .collect();
        (**self)
            .invoke(handle, &borrowed)
            .map(Scalar::into_core)
            .map_err(host_error)
    }
}

fn host_error(error: CallError) -> yamaa_core::function_invocation::HostError<FunctionError> {
    use yamaa_core::function_invocation::HostError;
    match error {
        CallError::Raised(error) => HostError::Raised(error),
        CallError::InvalidResult(error) => HostError::InvalidResult(error),
    }
}

fn classify(failure: &FunctionError) -> yamaa_application::file_application::Classification {
    use yamaa_adapters::callback::CallbackError;
    use yamaa_application::file_application::Classification;
    match failure {
        FunctionError::Exception { class, message, .. } => {
            Classification::Host(CallbackError::Exception {
                class: class.clone(),
                message: message.clone(),
            })
        }
        FunctionError::Rejected { reason, returned } => {
            Classification::Host(CallbackError::Rejected {
                reason: reason.clone(),
                returned: returned.clone(),
            })
        }
        FunctionError::Representation { message, .. } => {
            Classification::Host(CallbackError::Rejected {
                reason: message.clone(),
                returned: None,
            })
        }
        FunctionError::Scalar { reason } => Classification::Host(CallbackError::Rejected {
            reason: (*reason).to_owned(),
            returned: None,
        }),
        FunctionError::Lock(findings) => Classification::Lock(
            findings
                .iter()
                .map(|finding| finding.clone().into_core())
                .collect(),
        ),
        _ => Classification::Opaque,
    }
}

/// One specification's static check: its issues, the fields it took on trust
/// and what locates the issues.
pub(crate) struct Checked {
    pub(crate) issues: Vec<yamaa_core::diagnostic::Diagnostic>,
    pub(crate) unverified: Vec<yamaa_core::specification::UnverifiedField>,
    pub(crate) locator: Arc<Locator>,
}

impl From<yamaa_application::file_application::Checked> for Checked {
    fn from(checked: yamaa_application::file_application::Checked) -> Self {
        Self {
            issues: checked.issues,
            unverified: checked.unverified,
            locator: Arc::new(checked.locator),
        }
    }
}

/// The static check of one specification, its inputs' headers read with
/// `headers`. Only a cancelled token fails the call, with no issue.
pub(crate) fn run_check(
    shared: &EngineShared,
    specification: &str,
    environment: Option<&str>,
    headers: bool,
    observed: &Observed<'_>,
    token: &CancellationToken,
) -> Result<Checked, Cancelled> {
    observed_check(observed, token, || {
        yamaa_application::file_application::check_located(
            shared.language,
            yamaa_core::domain_entry::Request {
                specification,
                environment,
            },
            headers,
            resolver_bridge(shared),
        )
    })
}

/// [`run_check`] of the specification the project `read` lists at `index`.
pub(crate) fn run_listed_check(
    shared: &EngineShared,
    project: &str,
    (read, index): (&yamaa_application::project_scope::Project, usize),
    headers: bool,
    observed: &Observed<'_>,
    token: &CancellationToken,
) -> Result<Checked, Cancelled> {
    observed_check(observed, token, || {
        let resolver = resolver_bridge(shared);
        read.check(index, project, shared.language, headers, resolver)
    })
}

fn observed_check(
    observed: &Observed<'_>,
    token: &CancellationToken,
    check: impl FnOnce() -> yamaa_application::file_application::Checked,
) -> Result<Checked, Cancelled> {
    if token.is_cancelled() {
        return Err(Cancelled);
    }
    let preparation = yamaa_core::application_observer::Phase::Preparation;
    let checked = observed.phase(preparation, check, |checked| {
        crate::outcome::fails(&checked.issues)
    });
    Ok(checked.into())
}

/// [`run_check`] of a fragment checked on the parent a caller names (#3694).
/// A specification that is no fragment refuses that parent: the call fails
/// with the issue that says so, located in no file.
pub(crate) fn run_check_on(
    shared: &EngineShared,
    specification: &str,
    environment: Option<&str>,
    (parent, headers): (&str, bool),
    observed: &Observed<'_>,
    token: &CancellationToken,
) -> Result<Checked, Failure> {
    let action = Action::Read(specification);
    if token.is_cancelled() {
        return Err(Failure::cancelled(action));
    }
    observed
        .phase(
            yamaa_core::application_observer::Phase::Preparation,
            || {
                yamaa_application::file_application::check_fragment_located(
                    shared.language,
                    yamaa_core::domain_entry::Request {
                        specification,
                        environment,
                    },
                    parent,
                    headers,
                    resolver_bridge(shared),
                )
            },
            |checked| {
                checked
                    .as_ref()
                    .map_or(true, |checked| crate::outcome::fails(&checked.issues))
            },
        )
        .map(Checked::from)
        .map_err(|refusal| Failure::from_issues(action, &refusal))
}

/// One compiled request. Either keeps what locates the issues of its runs
/// (P-ISSUE-1).
pub(crate) enum Compiled {
    Ready(
        Box<yamaa_application::file_preparation::FileSpecification>,
        Arc<Locator>,
    ),
    Refused {
        issues: Vec<yamaa_core::diagnostic::Diagnostic>,
        name: Option<String>,
        locator: Arc<Locator>,
    },
}

impl Compiled {
    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Self::Ready(prepared, _) => prepared.run().document().domain(),
            Self::Refused { name, .. } => name.as_deref(),
        }
    }

    pub(crate) fn locator(&self) -> &Arc<Locator> {
        match self {
            Self::Ready(_, locator) | Self::Refused { locator, .. } => locator,
        }
    }
}

/// The Preparation half of a build. No study input is captured or read.
pub(crate) fn compile(
    shared: &EngineShared,
    specification: &str,
    environment: Option<&str>,
    scope: yamaa_core::application_observer::Scope<'_>,
) -> Compiled {
    let prepared = yamaa_core::domain_entry::compile(scope, || {
        yamaa_application::file_application::select(
            shared.language,
            yamaa_core::domain_entry::Request {
                specification,
                environment,
            },
            resolver_bridge(shared),
        )
    });
    match prepared {
        Ok(prepared) => {
            let locator = Arc::new(yamaa_application::issue_location::prepared(&prepared));
            Compiled::Ready(Box::new(prepared), locator)
        }
        Err(error) => Compiled::Refused {
            issues: yamaa_application::project_application::selection_failure(&error),
            name: match &error {
                yamaa_application::file_workflow::SelectionError::Compile(rejected) => {
                    rejected.run().document.domain().map(str::to_owned)
                }
                yamaa_application::file_workflow::SelectionError::Preparation(_) => None,
            },
            locator: Arc::new(yamaa_application::issue_location::selection(&error)),
        },
    }
}

/// Study values supplied to one attempt, never stored in its compiled plan.
#[derive(Default)]
pub(crate) struct RunInputs {
    pub(crate) held: Option<Arc<yamaa_adapters::file_resources::HeldArtifacts>>,
    pub(crate) frames: std::collections::BTreeMap<String, crate::InputFrame>,
    /// The partitions of this run that derive at once, when a project run
    /// gives the member a share of its threads (#4193); otherwise the
    /// engine's partitions say.
    pub(crate) threads: Option<std::num::NonZeroUsize>,
}

/// The Build and Finished half: one run of a compiled request in its own
/// resource scope. A refused compilation's run returns its held refusal and
/// performs no resource, activation or study work. A run divides its driver
/// input as the engine's partitions ask (#3697), and polls `token` at every
/// checkpoint of its dataset's schedule, between partitions and before each
/// batch of project-function calls (#2822).
pub(crate) fn run(
    shared: &EngineShared,
    specification: &str,
    compiled: &Compiled,
    inputs: RunInputs,
    observed: &Observed<'_>,
    token: &CancellationToken,
) -> Build {
    run_with(
        shared,
        specification,
        compiled,
        inputs,
        observed,
        token,
        None,
    )
    .0
}

/// One run of a compiled request whose output is read as a stream (#3697):
/// [`run`], building no output table.
#[cfg(feature = "arrow")]
pub(crate) fn run_streamed(
    shared: &EngineShared,
    specification: &str,
    compiled: &Compiled,
    inputs: RunInputs,
    observed: &Observed<'_>,
    token: &CancellationToken,
    rows: std::num::NonZeroUsize,
) -> (Build, Option<PublicBatches>) {
    run_with(
        shared,
        specification,
        compiled,
        inputs,
        observed,
        token,
        Some(rows),
    )
}

#[cfg(feature = "arrow")]
pub(crate) type PublicBatches = yamaa_adapters::public_table::PublicBatches;
#[cfg(not(feature = "arrow"))]
type PublicBatches = ();

fn run_with(
    shared: &EngineShared,
    specification: &str,
    compiled: &Compiled,
    inputs: RunInputs,
    observed: &Observed<'_>,
    token: &CancellationToken,
    rows: Option<std::num::NonZeroUsize>,
) -> (Build, Option<PublicBatches>) {
    let cancelled = || token.is_cancelled();
    let partitioning = shared
        .partitioning
        .map(|partitioning| yamaa_core::dataset::Partitioning {
            threads: inputs.threads.unwrap_or(partitioning.threads),
            ..partitioning
        });
    let scope = yamaa_core::application_observer::Scope::new(observed)
        .cancellable(&cancelled)
        .partitioned(partitioning);
    let measured = observed.measured().clone();
    let locator = Arc::clone(compiled.locator());
    let prepared = match compiled {
        Compiled::Ready(prepared, _) => prepared,
        Compiled::Refused { issues, .. } => {
            yamaa_core::domain_entry::finish(scope);
            let build = Build::new(Err(issues.clone()), Vec::new(), measured, shared, locator);
            return (build, None);
        }
    };
    let view = match rows {
        Some(_) => HostView::Deferred,
        None => HostView::Table,
    };
    let built = yamaa_core::domain_entry::run(scope, || {
        Ok::<_, Infallible>(run_member(
            shared,
            specification,
            prepared,
            inputs,
            scope,
            view,
        ))
    });
    let (result, failures, dataset) = match built {
        Ok(built) => built,
        Err(never) => match never {},
    };
    let build = Build::new(result, failures, measured, shared, locator);
    #[cfg(feature = "arrow")]
    let mut build = build;
    #[cfg(feature = "arrow")]
    let batches = rows.zip(dataset).and_then(|(rows, dataset)| {
        let projection = build.projection()?.to_vec();
        // The build checked that every batch can be built, as a table build
        // checks its table.
        PublicBatches::new(dataset, projection, rows).ok()
    });
    #[cfg(not(feature = "arrow"))]
    let batches = {
        let _ = (rows, dataset);
        None
    };
    #[cfg(feature = "arrow")]
    if let Some(batches) = &batches {
        build.streamed(batches.rows(), batches.schema().fields().len());
    }
    (build, batches)
}

type Ran = (
    Result<
        Box<yamaa_application::file_application::Domain>,
        Vec<yamaa_core::diagnostic::Diagnostic>,
    >,
    Vec<FunctionError>,
    Option<yamaa_core::dataset::Dataset>,
);

/// One run of a prepared member through the engine's host-functions port:
/// the embedder's project functions, or the empty port when it supplies none.
/// A member that calls no project function runs as a host runs it, with or
/// without a project; through the empty port, one that calls a project
/// function is refused before it reads any input (#3030 D110, D123, D221).
fn run_member(
    shared: &EngineShared,
    specification: &str,
    prepared: &yamaa_application::file_preparation::FileSpecification,
    inputs: RunInputs,
    scope: yamaa_core::application_observer::Scope<'_>,
    view: HostView,
) -> Ran {
    let aliases = prepared
        .run()
        .compiled()
        .sources()
        .iter()
        .map(|source| source.name.as_str())
        .collect::<Vec<_>>();
    let issues = inputs
        .frames
        .keys()
        .filter_map(|alias| yamaa_core::diagnostic::input_override(alias, &aliases))
        .collect::<Vec<_>>();
    if !issues.is_empty() {
        return (Err(issues), Vec::new(), None);
    }
    let frames = inputs
        .frames
        .into_iter()
        .map(|(alias, frame)| (alias, frame.into_adapter()))
        .collect();
    let mut run_scope = prepared.run_scope(None).with_inputs(frames);
    if let Some(held) = inputs.held {
        run_scope.hold(held);
    }
    let identity = shared.identity("domain", specification);
    // A streamed run moves its accepted dataset out of the attempt, once the
    // attempt's host failures are read.
    let streamed = |accepted: bool| view == HostView::Deferred && accepted;
    let Some(mut functions) = shared.functions.as_deref() else {
        let (mut attempt, result) = yamaa_application::file_application::run_with_view(
            prepared,
            &mut run_scope,
            &mut Empty::<FunctionError>::new(),
            classify,
            identity,
            scope,
            view,
        );
        let dataset = streamed(result.as_ref().is_ok_and(Domain::accepted))
            .then(|| yamaa_application::file_application::take_dataset(&mut attempt))
            .flatten();
        return (result.map(Box::new), Vec::new(), dataset);
    };
    let (mut attempt, result) = yamaa_application::file_application::run_with_view(
        prepared,
        &mut run_scope,
        &mut functions,
        classify,
        identity,
        scope,
        view,
    );
    let mut failures = Vec::new();
    if prepared.run().has_project() {
        yamaa_application::project_attempt::visit_host_failures(&attempt, |_, failure| {
            failures.push(failure.clone());
        });
    }
    let dataset = streamed(result.as_ref().is_ok_and(Domain::accepted))
        .then(|| yamaa_application::file_application::take_dataset(&mut attempt))
        .flatten();
    (result.map(Box::new), failures, dataset)
}

/// The specification and project identities a request compiles to, resolved
/// now exactly as compilation resolves them (#3069). A caller resolver
/// names files by the references it is given, so those are the identities.
/// `None` when a local path cannot be resolved; such a request compiles and
/// reports why, and nothing is kept for it.
pub(crate) fn request_identity(
    shared: &EngineShared,
    request: &crate::engine::Request<'_>,
) -> Option<crate::api::PlanKey> {
    if shared.resolver.is_some() {
        return Some((
            request.specification.to_owned(),
            request.environment.map(str::to_owned),
        ));
    }
    let identity = |written| yamaa_adapters::file_configuration::caller_identity(written).ok();
    let specification = identity(request.specification)?;
    let environment = match request.environment {
        Some(environment) => Some(identity(environment)?),
        None => None,
    };
    Some((specification, environment))
}

/// Whether two engine configurations compile and run alike.
pub(crate) fn same_authority(left: &EngineShared, right: &EngineShared) -> bool {
    left.language == right.language
        && match (&left.resolver, &right.resolver) {
            (None, None) => true,
            (Some(left), Some(right)) => Arc::ptr_eq(&left.inner, &right.inner),
            _ => false,
        }
}

/// Whether every file a compiled request holds still has the bytes it was
/// compiled from. A refused compilation is never reused, so it reports
/// `false`.
pub(crate) fn unchanged(compiled: &Compiled) -> bool {
    let Compiled::Ready(prepared, _) = compiled else {
        return false;
    };
    prepared.verify_metadata().is_ok()
}
