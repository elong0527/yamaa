//! One submission section's composition, as both public hosts compose it:
//! the Define service, the reads it makes through the engine's resolver, and
//! the files a save of it publishes.
use crate::{
    file_configuration, file_preparation, file_project, file_publication,
    file_resources::{self, Resources},
    project_application,
    project_source::OwnedEnvironment,
    specification_source::PreparedDocument,
};
use std::path::Path;
use yamaa_core::{
    define, diagnostic::Diagnostic, project_environment::Submission, project_function::Language,
    submission_composition::Finding,
};

mod service;
#[derive(Debug)]
pub enum Failure {
    Project(project_application::Error),
    /// A specification the section lists at `listing` (`adam.specs[1]`)
    /// that did not prepare for a refusal at one of its `schema` links: each
    /// refusal is named under the listing, as when composition reads the
    /// link itself, since two listed specifications may declare the same
    /// input.
    ListedLink {
        listing: String,
        error: project_application::Error,
    },
    Resource {
        path: String,
        written: String,
        error: file_resources::Error,
    },
    ClassifiedResource {
        error: file_resources::Error,
        diagnostic: Box<Diagnostic>,
    },
    Metadata(Vec<Finding>),
    Diagnostic(Vec<Diagnostic>),
    TargetAdmission {
        index: usize,
        error: file_publication::Error,
    },
    Publication {
        index: usize,
        error: file_publication::Error,
    },
}
use service::Extent;
pub use service::PublicationState;
/// Representation and original opaque failure owner for both public hosts.
pub struct Define {
    reads: Reads,
    application: service::Application,
    /// The section composed, whose `define` decides where its files go.
    section: Submission,
    failure: Option<Failure>,
    issues: Vec<Diagnostic>,
}
#[derive(Debug)]
pub struct SaveError;
impl Define {
    /// Compose `section`'s submission from the project file `environment`,
    /// reading it and everything it declares through `resolver`: the
    /// caller's, or the local file resolver without one. The caller selects
    /// a section the project declares (PROJECT-14).
    pub fn prepare(
        environment: &str,
        section: Submission,
        created: Option<&str>,
        installed: &str,
        host: Option<Language>,
        resolver: Option<std::sync::Arc<dyn crate::host_resources::Resolver>>,
    ) -> Self {
        Self::compose(
            environment,
            section,
            (created, installed),
            Extent::Complete,
            host,
            resolver,
        )
    }
    /// Compose `section` as [`Define::prepare`] does up to the first read of
    /// a published artifact, and no further: what composition refuses from
    /// the project file and the specifications alone, which a project check
    /// reports (PROJECT-7). It holds no file to save, so its creation time,
    /// fixed rather than read from the clock, is never written (DEFINE-3).
    pub fn admit(
        environment: &str,
        section: Submission,
        installed: &str,
        host: Option<Language>,
        resolver: Option<std::sync::Arc<dyn crate::host_resources::Resolver>>,
    ) -> Self {
        Self::compose(
            environment,
            section,
            (Some("1970-01-01T00:00:00"), installed),
            Extent::Metadata,
            host,
            resolver,
        )
    }
    fn compose(
        environment: &str,
        section: Submission,
        (created, installed): (Option<&str>, &str),
        extent: Extent,
        host: Option<Language>,
        resolver: Option<std::sync::Arc<dyn crate::host_resources::Resolver>>,
    ) -> Self {
        let mut reads = Reads {
            resources: None,
            resolver,
            host,
            environment: None,
            environment_written: String::new(),
            specifications: Vec::new(),
        };
        let attempt = service::Application::prepare(
            &mut reads,
            service::Request {
                environment,
                section,
                created,
                installed,
                extent,
            },
        );
        let mut result = Self {
            reads,
            application: attempt.application,
            section,
            failure: None,
            issues: Vec::new(),
        };
        if let Err(failure) = attempt.outcome {
            result.refuse(failure);
        }
        result
    }
    fn refuse(&mut self, failure: Failure) {
        // A publication failure names the file of the section it stopped at.
        let written = match &failure {
            Failure::TargetAdmission { index, .. } | Failure::Publication { index, .. } => self
                .application
                .artifacts()
                .nth(*index)
                .map_or("", |(written, _, _)| written),
            _ => "",
        };
        self.issues = crate::file_application::collect(issues(&failure, written));
        self.failure = Some(failure);
    }
    pub fn issues(&self) -> &[Diagnostic] {
        &self.issues
    }
    /// What locates the composition's issues (P-ISSUE-1): the project file
    /// and the files it reads, and each specification a section lists,
    /// linked from the listing that names it (`sdtm.specs[0]`).
    pub fn locator(&self) -> crate::issue_location::Locator {
        crate::issue_location::project(
            self.reads
                .environment
                .as_deref()
                .map(Into::into)
                .unwrap_or_default(),
            self.reads
                .specifications
                .iter()
                .map(|(path, _, document)| (path.as_str(), &**document)),
            &self
                .reads
                .resources
                .as_ref()
                .map(Resources::retain_metadata_sources)
                .unwrap_or_default(),
        )
    }
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }
    pub fn artifacts(&self) -> impl ExactSizeIterator<Item = (&str, &[u8], PublicationState)> {
        self.application.artifacts()
    }
    pub fn capture_reads(&self) -> usize {
        self.reads
            .resources
            .as_ref()
            .map_or(0, Resources::capture_reads)
    }
    /// The files a save of this composition writes, in publication order:
    /// each transport file, then define.xml (JSON-14). `None` when the
    /// composition, or an earlier save of it, failed: it writes nothing, and
    /// the save stops at it (PROJECT-13).
    pub fn plan(&self) -> Option<Vec<crate::publication::File<'_>>> {
        if self.application.failed() {
            return None;
        }
        Some(
            self.application
                .files()
                .map(|(target, written, bytes)| crate::publication::File {
                    target,
                    written,
                    bytes,
                    partitions: &[],
                })
                .collect(),
        )
    }
    /// What the latest save did with this composition's files: `committed`
    /// replaced their targets, and, when the save stopped at one of them,
    /// which and why. A stop fails the composition, whose issues then say why;
    /// an earlier file that names the same target is this composition's own.
    pub fn record(
        &mut self,
        committed: usize,
        stopped: Option<(usize, crate::publication::Cause)>,
    ) {
        use crate::publication::Cause;
        let written = |position: usize| {
            self.application
                .artifacts()
                .nth(position)
                .map_or("", |(written, _, _)| written)
        };
        let failure = stopped.map(|(index, cause)| match cause {
            Cause::Target(error) => Failure::TargetAdmission { index, error },
            Cause::Collision { earlier } => Failure::Metadata(vec![define::shared_target(
                written(earlier),
                written(index),
            )]),
            Cause::Stage(error) | Cause::Commit(error) => Failure::Publication { index, error },
            // A composition's whole files are never asked between partitions.
            Cause::Cancelled => Failure::Publication {
                index,
                error: crate::file_publication::Error::Host(
                    crate::host_resources::Failure::Cancelled,
                ),
            },
            Cause::Unwind(_) => Failure::Diagnostic(vec![define::publication_diagnostic(
                index,
                written(index),
                define::PublicationFailure::Publication,
                "publication unwound".into(),
            )]),
        });
        // A target the walk cannot reach fails with its file rule's condition
        // at the section's `define`, which places every file of the section,
        // naming the file as written (#3030 D189); the failure keeps its
        // original error.
        let unreached = match &failure {
            Some(
                Failure::TargetAdmission { index, error } | Failure::Publication { index, error },
            ) => match error {
                file_publication::Error::Unreachable(cause) => cause.target_diagnostic(
                    Some(&format!(
                        "{}.define",
                        yamaa_core::project_scope::key(self.section)
                    )),
                    written(*index),
                ),
                _ => None,
            },
            _ => None,
        };
        self.application.record(committed, failure.as_ref());
        if let Some(failure) = failure {
            self.refuse(failure);
            if let Some(issue) = unreached {
                self.issues = vec![issue];
            }
        }
    }
    /// A save that stopped at this composition for `issues` of its own,
    /// before any of its files was written.
    pub fn refuse_save(&mut self, issues: Vec<Diagnostic>) {
        let failure = Failure::Diagnostic(issues);
        self.application.record(0, Some(&failure));
        self.refuse(failure);
    }
    /// Save this composition alone, as an outcome of one member saves it.
    pub fn save(&mut self) -> Result<bool, SaveError> {
        self.save_with(|_| Ok(()))
    }
    /// [`Self::save`], calling `before` with each file's position before it
    /// is committed.
    pub(crate) fn save_with(
        &mut self,
        before: impl FnMut(usize) -> Result<(), file_publication::Error>,
    ) -> Result<bool, SaveError> {
        let saved = match self.plan() {
            Some(files) => {
                crate::publication::stage(&files).and_then(|staged| staged.commit_with(before))
            }
            None => return Err(SaveError),
        };
        match saved {
            Ok(paths) => {
                self.record(paths.len(), None);
                Ok(true)
            }
            Err(stop) => {
                self.record(stop.committed, Some((stop.file, stop.cause)));
                Err(SaveError)
            }
        }
    }
}
/// The current UTC time as a composition records it when `created` is
/// omitted (DEFINE-3), so that one submission can give every section the
/// same time; `None` when the system clock gives no time the calendar
/// admits, before 1970 or after the year 9999.
pub fn current_time() -> Option<String> {
    utc_seconds().and_then(yamaa_core::define::utc_time)
}

/// Whole seconds since the UTC epoch, from the system clock.
fn utc_seconds() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs())
}

/// What a composition reads: the project file, the specifications its
/// sections list and the files they declare, captured through the caller's
/// resolver or the local file resolver, with the written paths they resolve
/// to and the targets a save writes.
struct Reads {
    resources: Option<Resources>,
    /// The caller's resolver, which serves the project file under the name
    /// it is given; the local file resolver reads a caller path without one.
    resolver: Option<std::sync::Arc<dyn crate::host_resources::Resolver>>,
    /// The host language, or none for an engine that claims no host language.
    host: Option<Language>,
    environment: Option<std::sync::Arc<OwnedEnvironment>>,
    environment_written: String,
    specifications: Vec<(String, String, std::sync::Arc<PreparedDocument>)>,
}
impl Reads {
    fn resources(&self) -> &Resources {
        self.resources.as_ref().expect("selected resource owner")
    }
    fn resources_mut(&mut self) -> &mut Resources {
        self.resources.as_mut().expect("selected resource owner")
    }
    fn metadata_diagnostic(
        &self,
        identity: &str,
        failure: yamaa_core::resource::ResourceFailure,
    ) -> Option<yamaa_core::diagnostic::Diagnostic> {
        for (field, written, document) in &self.specifications {
            if let Some(diagnostic) =
                crate::changed_metadata::specification(field, written, document, identity, failure)
            {
                return Some(diagnostic);
            }
        }
        let environment = self.environment.as_ref()?;
        crate::changed_metadata::environment(
            &crate::changed_metadata::Environment {
                written: &self.environment_written,
                host: self.host,
                root: environment.root(),
                parents: environment.parents(),
                project: environment.project()?,
                lock: environment.lock(),
                captures: environment.captures(),
            },
            identity,
            failure,
        )
    }
    fn capture_environment(
        &mut self,
        written: &str,
    ) -> Result<std::sync::Arc<OwnedEnvironment>, Failure> {
        // A project file that cannot be read is the caller's own path, named
        // as given (FILE-7, FILE-8, FILE-11).
        let unreadable = |error: &file_resources::Error| {
            Failure::Diagnostic(vec![crate::file_resources::caller_read_failure(
                written, error,
            )])
        };
        let (resources, entry) = match &self.resolver {
            Some(resolver) => (
                Resources::with_resolver(std::sync::Arc::clone(resolver), written),
                written.to_owned(),
            ),
            None => file_configuration::resources(written)
                .map_err(|file_configuration::Error::Path(error)| unreadable(&error))?,
        };
        self.resources = Some(resources);
        self.environment_written = written.into();
        let closures = crate::document::Closures::shipped()
            .map_err(|error| Failure::Project(project_application::Error::Schema(error)))?;
        let host = self.host;
        let environment =
            file_project::capture_environment(self.resources_mut(), &entry, host, closures)
                .map_err(|error| match error {
                    file_project::Error::Resource(error) => unreadable(&error),
                    error => Failure::Project(project_application::Error::Project(error)),
                })?;
        let environment = std::sync::Arc::new(environment);
        self.environment = Some(std::sync::Arc::clone(&environment));
        Ok(environment)
    }
    fn environment(environment: &std::sync::Arc<OwnedEnvironment>) -> service::EnvironmentView<'_> {
        service::EnvironmentView {
            project: environment
                .project()
                .expect("a captured environment holds its project"),
            catalogue: environment.environment().catalogue(),
            source: &environment.root().source().identity,
            analysis: environment.analysis_results(),
        }
    }
    fn capture_specification(
        &mut self,
        path: &str,
        declaring: &str,
        written: &str,
    ) -> Result<std::sync::Arc<PreparedDocument>, Failure> {
        // A project reads the header of a specification it lists at the
        // listing, as reading the project does (SCHEMA-2).
        let versioned = self
            .environment
            .as_ref()
            .and_then(|environment| environment.project())
            .is_some();
        if let Some(identity) = versioned
            .then(|| self.resources().resolve_from(declaring, written).ok())
            .flatten()
        {
            if let Some(refused) = file_preparation::refused_header(
                self.resources_mut(),
                declaring,
                written,
                &identity,
                path,
            ) {
                return Err(Failure::Diagnostic(vec![refused]));
            }
        }
        let document =
            file_preparation::prepare_document_from(self.resources_mut(), Some(declaring), written)
                .map_err(|error| match error {
                    // A listed file the walk cannot reach fails at its listing, as
                    // reading the project refuses it (FILE-11, #3030 D188).
                    file_preparation::Error::Resource(
                        error @ (file_resources::Error::Missing
                        | file_resources::Error::NotRegularFile
                        | file_resources::Error::Symlink),
                    ) => match file_resources::resource_failure(&error) {
                        Some(failure) => Failure::ClassifiedResource {
                            diagnostic: Box::new(failure.field_diagnostic(path, written)),
                            error,
                        },
                        None => Failure::Project(project_application::Error::Project(
                            file_project::Error::Document(file_preparation::Error::Resource(error)),
                        )),
                    },
                    error if error.at_link() => Failure::ListedLink {
                        listing: path.into(),
                        error: project_application::Error::Project(file_project::Error::Document(
                            error,
                        )),
                    },
                    error => Failure::Project(project_application::Error::Project(
                        file_project::Error::Document(error.entry_field(path, written)),
                    )),
                })?;
        let document = std::sync::Arc::new(document);
        self.specifications.push((
            path.into(),
            written.into(),
            std::sync::Arc::clone(&document),
        ));
        Ok(document)
    }
    /// Each input of the listed specification `document` whose `schema` link
    /// names a producer, with that producer's `domain`, read as checking the
    /// specification reads its links (INPUT-10): the predecessor dataset the
    /// input is (SUB-20). A link that cannot be read fails as it does there,
    /// at its field under `listing`, the listing that names the specification.
    fn producers(
        &mut self,
        listing: &str,
        document: &PreparedDocument,
    ) -> Result<Vec<(String, String)>, Failure> {
        let mut origin = None;
        let links = file_preparation::capture_links(self.resources_mut(), document, &mut origin)
            .map_err(|error| {
                Failure::Project(project_application::Error::Project(
                    file_project::Error::Document(error.listed(listing)),
                ))
            })?;
        Ok(links
            .iter()
            .filter_map(|link| {
                let producer = link.document.as_deref()?;
                let domain = yamaa_core::producer_contract::domain(producer.document())?;
                Some((link.dataset.clone(), domain.to_owned()))
            })
            .collect())
    }
    fn specification(
        document: &std::sync::Arc<PreparedDocument>,
    ) -> service::SpecificationView<'_> {
        use yamaa_core::schema::DocumentNode as N;
        let model = document.document();
        let inputs = model
            .field(model.root(), "input")
            .and_then(|node| match &model.nodes()[node] {
                N::Mapping(fields) => Some(fields),
                _ => None,
            })
            .into_iter()
            .flatten()
            .filter_map(|&(key, _)| match &model.nodes()[key] {
                N::Text(name) => Some(name.as_str()),
                _ => None,
            })
            .filter_map(|name| {
                document
                    .written_input_origin(name, "path")
                    .map(|origin| (name, origin))
            })
            .collect();
        service::SpecificationView {
            document: model,
            tree: document.tree(),
            source: &document.source().identity,
            output: document.written_output_origin(),
            report: document.written_output_field_origin("report"),
            inputs,
        }
    }
    fn location(&self, path: &str, declaring: &str, written: &str) -> Result<String, Failure> {
        self.resources()
            .location_from(declaring, written)
            .map_err(|error| resource(path, written, error))
    }
    fn transport_written(&self, define: &str, file: &str) -> String {
        // Written paths use `/` separators; the file replaces the final one.
        match define.rfind('/') {
            Some(separator) => format!("{}{file}", &define[..=separator]),
            None => file.into(),
        }
    }
    fn same_location(&self, left: &str, right: &str) -> bool {
        crate::file_resources::same_location(left, right)
    }
    fn package_reference(&self, target: &str, define: &str) -> Option<String> {
        package_reference(
            Path::new(target),
            Path::new(define).parent().expect("admitted file location"),
        )
    }
    fn define_name(&self, location: &str) -> String {
        Path::new(location)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("admitted define name")
            .into()
    }
    /// Verify every held metadata snapshot again before the composition is
    /// published. A changed or deleted one is named by the identity its
    /// document holds, whichever resolver serves the composition, so it fails
    /// with FILE-10's condition, `resource_path_content_changed` or
    /// `resource_path_missing`, at the field that declared it.
    fn verify_metadata(&mut self, path: &str, source: &str) -> Result<(), Failure> {
        use yamaa_core::resource::ResourceFailure as R;
        self.resources().verify_held().map_err(|(identity, error)| {
            let Some(failure) = file_resources::resource_failure(&error)
                .filter(|failure| matches!(failure, R::ContentChanged | R::Missing))
            else {
                return resource(path, source, error);
            };
            if let Some(diagnostic) = self.metadata_diagnostic(&identity, failure) {
                return Failure::ClassifiedResource {
                    error,
                    diagnostic: Box::new(diagnostic),
                };
            }
            if failure == R::Missing {
                return resource(path, source, error);
            }
            // Keep a change opaque when no retained authored occurrence can
            // supply its required diagnostic context.
            Failure::Project(project_application::Error::Project(
                file_project::Error::Resource(error),
            ))
        })
    }

    fn capture_published(
        &mut self,
        path: &str,
        declaring: &str,
        written: &str,
    ) -> Result<std::sync::Arc<[u8]>, Failure> {
        self.resources_mut()
            .capture_from(declaring, written)
            .map(|(bytes, _)| bytes)
            .map_err(|error| resource(path, written, error))
    }
    fn read_report(
        &mut self,
        path: &str,
        declaring: &str,
        written: &str,
    ) -> Result<Option<yamaa_core::run_report::Recorded>, Failure> {
        let (bytes, _) = self
            .resources_mut()
            .capture_from(declaring, written)
            .map_err(|error| resource(path, written, error))?;
        Ok(crate::run_report::recorded(&bytes, written))
    }
    fn target(
        &self,
        path: &str,
        declaring: &str,
        written: &str,
    ) -> Result<crate::publisher::AnchoredTarget, Failure> {
        self.resources()
            .publication_target_from(declaring, written)
            .map_err(|error| resource(path, written, error))
    }
}
// Component comparison preserves literal report spellings while respelling
// components as the descriptor-backed file adapter does: case-insensitively on
// Windows only, since a reference respells rather than refuses.
fn package_reference(target: &Path, parent: &Path) -> Option<String> {
    let mut components = target.components();
    for base in parent.components() {
        let component = components.next()?.as_os_str().to_str()?;
        if !crate::file_resources::same_spelling(component, base.as_os_str().to_str()?) {
            return None;
        }
    }
    let relative = components.as_path().to_str()?;
    (!relative.is_empty()).then(|| relative.replace('\\', "/"))
}
fn resource(path: &str, written: &str, error: file_resources::Error) -> Failure {
    Failure::Resource {
        path: path.into(),
        written: written.into(),
        error,
    }
}
/// The issues of `failure`; `written` is the file a publication failure
/// stopped at, as the section writes it.
fn issues(failure: &Failure, written: &str) -> Vec<Diagnostic> {
    match failure {
        Failure::Project(error) => project_application::failure(error),
        Failure::ListedLink { listing, error } => project_application::failure(error)
            .into_iter()
            .map(|mut issue| {
                file_preparation::listed(listing, &mut issue);
                issue
            })
            .collect(),
        // Submission findings record no geometry of their own.
        Failure::Metadata(findings) => findings
            .iter()
            .map(|finding| {
                Diagnostic::new(
                    finding.code,
                    vec![finding.path.clone()],
                    finding.context.clone(),
                )
            })
            .collect(),
        Failure::Diagnostic(findings) => findings.clone(),
        Failure::ClassifiedResource { diagnostic, .. } => vec![(**diagnostic).clone()],
        Failure::Resource {
            path,
            written,
            error,
        } => {
            if let file_resources::Error::WrittenForm(failure) = error {
                return vec![failure.field_diagnostic(path, written)];
            }
            use define::ResourceObservation as R;
            use file_resources::Error as E;
            let observation = match error {
                E::Host(_) => R::Unreadable,
                E::Missing => R::Missing,
                E::Unreadable => R::Unreadable,
                E::NotRegularFile => R::NotRegularFile,
                E::InvalidRoot => R::InvalidRoot,
                E::InvalidBase => R::InvalidBase,
                E::InvalidPath | E::WrittenForm(_) => R::InvalidPath,
                E::OutsideRoots => R::OutsideRoots,
                E::Symlink => R::Symlink,
                E::Changed => R::Changed,
                E::Limit(error) => R::Limit(*error),
            };
            vec![define::resource_diagnostic(path, written, observation)]
        }
        Failure::TargetAdmission { index, error } => vec![define::publication_diagnostic(
            *index,
            written,
            define::PublicationFailure::TargetAdmission(
                crate::file_application::publication_fault(error),
            ),
            error.message(),
        )],
        Failure::Publication { index, error } => vec![define::publication_diagnostic(
            *index,
            written,
            define::PublicationFailure::Publication,
            error.message(),
        )],
    }
}

#[cfg(feature = "yaml")]
#[cfg(test)]
mod publication_failure_tests;
