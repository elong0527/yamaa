//! One operation's outcome: its members, in run order, and the project-level
//! issues that refused the whole operation. The public views in [`crate::api`]
//! read it, and each computes its status from the issues and the work; nothing
//! here stores a status.

use std::ops::Range;
use std::sync::Arc;

use yamaa_application::file_application::Admitted;
use yamaa_application::project_scope::identify;
use yamaa_application::publication::{self, Cause};
use yamaa_core::diagnostic::Diagnostic;

use crate::api::{Run, Status};
use crate::cancel::CancellationToken;
use crate::diagnostic::{Locator, Report, Severity};
use crate::engine::Build;
use crate::error::Failure;
use crate::internal::EngineShared;
use crate::progress::{Measured, Timings};
use crate::text::Action;

pub(crate) fn fails(issues: &[Diagnostic]) -> bool {
    issues
        .iter()
        .any(|issue| crate::diagnostic::severity(issue) == Severity::Error)
}

pub(crate) struct Outcome {
    pub(crate) members: Vec<Member>,
    pub(crate) issues: Vec<Diagnostic>,
    pub(crate) locator: Arc<Locator>,
    pub(crate) progress_cause: Option<crate::host::functions::HostPayload>,
}

pub(crate) struct Member {
    pub(crate) name: Option<String>,
    /// The specification a project operation's issues name as their entry;
    /// absent for an operation on one specification.
    pub(crate) identity: Option<String>,
    pub(crate) work: Work,
    /// What a check's or a composition's timings are read from; a build
    /// keeps its own, and work that never ran has none (#3762).
    pub(crate) measured: Option<Measured>,
}

pub(crate) enum Work {
    Checked(Vec<Diagnostic>, Arc<Locator>),
    Built(Box<Run>),
    Composed(Box<DefineBuild>),
}

impl Member {
    pub(crate) fn issues(&self) -> Vec<Diagnostic> {
        let mut issues = match &self.work {
            Work::Checked(issues, _) => issues.clone(),
            Work::Built(run) => run.build.issues(),
            Work::Composed(define) => define.issues(),
        };
        if let Some(identity) = &self.identity {
            identify(&mut issues, identity);
        }
        issues
    }

    fn locator(&self) -> &Locator {
        match &self.work {
            Work::Checked(_, locator) => locator,
            Work::Built(run) => run.build.locator(),
            Work::Composed(define) => &define.locator,
        }
    }

    pub(crate) fn report(&self) -> Report {
        Report::located(&self.issues(), self.locator())
    }

    pub(crate) fn status(&self) -> Status {
        match &self.work {
            Work::Checked(issues, _) => Status::of_all(issues, []),
            Work::Built(run) => run.status(),
            Work::Composed(define) => Status::of_all(define.composed(), []),
        }
    }

    pub(crate) fn run(&self) -> Option<&Run> {
        match &self.work {
            Work::Built(run) => Some(run),
            _ => None,
        }
    }

    /// The phases the member ran, in the order they started.
    pub(crate) fn timings(&self) -> Timings {
        match (&self.work, &self.measured) {
            (Work::Built(run), _) => run.build.timings(),
            (_, Some(measured)) => measured.timings(),
            (_, None) => Timings::default(),
        }
    }
}

/// One submission section's composition with its rendered artifacts. Only
/// the save of the submission that holds it writes, through the resolver.
pub(crate) struct DefineBuild {
    inner: yamaa_application::file_define::Define,
    /// The issues of the composition as it was made: a later save's refusal
    /// joins its issues, never these.
    composed: Vec<Diagnostic>,
    locator: Arc<Locator>,
}

impl DefineBuild {
    /// The caller has found that the project declares `section` (PROJECT-14).
    pub(crate) fn compose(
        shared: &EngineShared,
        project: &str,
        section: yamaa_core::project_environment::Submission,
        created: Option<&str>,
        installed: &str,
    ) -> Self {
        let inner = yamaa_application::file_define::Define::prepare(
            project,
            section,
            created,
            installed,
            shared.language,
            crate::internal::resolver_bridge(shared),
        );
        let composed = inner.issues().to_vec();
        let locator = Arc::new(inner.locator());
        Self {
            inner,
            composed,
            locator,
        }
    }

    /// The composition's issues, with those of a save that stopped at it.
    pub(crate) fn issues(&self) -> Vec<Diagnostic> {
        self.inner.issues().to_vec()
    }

    /// The composition's issues as it was made, before any save.
    pub(crate) fn composed(&self) -> &[Diagnostic] {
        &self.composed
    }

    /// The transport files of a section that composed: every artifact but
    /// its define.xml, which comes last (JSON-14).
    pub(crate) fn transports(&self) -> usize {
        self.inner.artifacts().len().saturating_sub(1)
    }

    /// The files a save of this composition writes, in publication order.
    /// `None` when the composition, or an earlier save of it, failed.
    pub(crate) fn plan(&self) -> Option<Vec<publication::File<'_>>> {
        self.inner.plan()
    }

    /// Record what a save did with this composition's files; a stop fails the
    /// composition, and its issues then say why.
    pub(crate) fn record(&mut self, committed: usize, stopped: Option<(usize, Cause)>) {
        self.inner.record(committed, stopped);
    }

    pub(crate) fn refuse(&mut self, issues: Vec<Diagnostic>) {
        self.inner.refuse_save(issues);
    }
}

impl Outcome {
    pub(crate) fn refused(issues: Vec<Diagnostic>, locator: Arc<Locator>) -> Self {
        Self {
            members: Vec::new(),
            issues,
            locator,
            progress_cause: None,
        }
    }

    /// The project-level issues, then every member's issues in run order,
    /// each located by the documents of the operation or member that found
    /// it (P-ISSUE-1).
    pub(crate) fn report(&self) -> Report {
        let mut report = Report::located(&self.issues, &self.locator);
        for member in &self.members {
            report.diagnostics.extend(member.report().diagnostics);
        }
        report
    }

    pub(crate) fn status(&self) -> Status {
        Status::of_all(&self.issues, self.members.iter().map(Member::status))
    }

    pub(crate) fn timings(&self) -> Timings {
        Timings::joined(self.members.iter().map(Member::timings))
    }

    pub(crate) fn save(
        &mut self,
        operation: Operation,
        subject: &str,
        token: &CancellationToken,
    ) -> Result<Vec<String>, Failure> {
        let parts = self
            .members
            .iter_mut()
            .filter_map(|member| match &mut member.work {
                Work::Built(run) => Some(Part::Built {
                    identity: member.identity.as_deref(),
                    build: &mut run.build,
                }),
                Work::Composed(define) => Some(Part::Composed { define }),
                Work::Checked(..) => None,
            })
            .collect();
        save(
            &self.issues,
            &self.locator,
            parts,
            operation,
            subject,
            token,
        )
        .map_err(|failure| failure.with_cause(self.progress_cause.clone()))
    }
}

/// The operation a save belongs to, which says which rule a save with
/// nothing to write breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operation {
    Run,
    ProjectRun,
    Submission,
}

pub(crate) enum Part<'a> {
    Built {
        identity: Option<&'a str>,
        build: &'a mut Build,
    },
    Composed {
        define: &'a mut DefineBuild,
    },
}

impl Part<'_> {
    fn issues(&self) -> Vec<Diagnostic> {
        match self {
            Self::Built {
                identity, build, ..
            } => {
                let mut issues = build.issues();
                if let Some(identity) = identity {
                    identify(&mut issues, identity);
                }
                issues
            }
            Self::Composed { define, .. } => define.issues(),
        }
    }

    fn report(&self) -> Report {
        let locator = match self {
            Self::Built { build, .. } => build.locator(),
            Self::Composed { define } => &define.locator,
        };
        Report::located(&self.issues(), locator)
    }

    fn refusal(&self, subject: &str, paths: Vec<String>) -> Failure {
        Failure::rejected(Action::Save(subject), &self.report()).with_paths(paths)
    }
}

struct Planned {
    part: usize,
    files: Range<usize>,
    admitted: Option<Admitted>,
}

/// Save `parts` as one save and return the absolute path of every file
/// written, with forward slashes, in publication order (D38). A caller's
/// resolver names each file by the reference its target reply gave.
///
/// 1. Plan every part's files, in member order: a run's declared report and
///    then its primary artifact (OUTPUT-10), or only its report when any run
///    failed (PROJECT-12); a section's transport files and then its
///    define.xml (JSON-14). A section that did not compose ends the plan: the
///    save stops at it, after the sections before it (PROJECT-13).
/// 2. Open every target, refusing a target that cannot be written and two
///    files that name one target, then stage every file beside its target,
///    a run's output one partition at a time (D264), polling `token` before
///    each partition after the first. Nothing is visible yet, so a save
///    stopped here writes nothing; a cancelled one removes every staged file
///    and fails with the cancellation's error text.
/// 3. Poll `token` once more (D74): a cancelled save removes every staged
///    file and fails with the cancellation's error text, writing nothing.
/// 4. Commit the files in order. The first that cannot replace its target
///    stops the save: the files before it stay, and the rest are removed.
///
/// A stop is recorded on its part, whose issues then say why; the refusal
/// carries those issues and the paths written before it (P-API-1). A save
/// that wrote every planned file still refuses when a run failed, with every
/// run's issues, or when a section stopped it, with that section's issues.
/// Every refusal is D39's error text for saving `subject`, whichever member
/// stopped it. A cancelled save records nothing on its parts, so the result
/// can be saved again.
pub(crate) fn save(
    refusal: &[Diagnostic],
    locator: &Locator,
    mut parts: Vec<Part<'_>>,
    operation: Operation,
    subject: &str,
    token: &CancellationToken,
) -> Result<Vec<String>, Failure> {
    let action = Action::Save(subject);
    if !refusal.is_empty() {
        return Err(Failure::rejected(
            action,
            &Report::located(refusal, locator),
        ));
    }
    if parts.is_empty() {
        let finding = match operation {
            Operation::Submission => yamaa_core::project_scope::submission_nothing_to_save(),
            Operation::Run | Operation::ProjectRun => {
                yamaa_core::project_scope::run_nothing_to_save()
            }
        };
        return Err(Failure::from_finding(action, finding));
    }
    let failed = parts
        .iter()
        .any(|part| matches!(part, Part::Built { build, .. } if !build.accepted()));

    let mut files = Vec::new();
    let mut planned = Vec::new();
    let mut ended = None;
    let mut unplanned = None;
    for (position, part) in parts.iter().enumerate() {
        let start = files.len();
        let admitted = match part {
            Part::Built { build, .. } => match build.plan(failed) {
                Ok(None) => continue,
                Ok(Some((own, admitted))) => {
                    files.extend(own);
                    Some(admitted)
                }
                Err(issues) => {
                    unplanned = Some((position, issues));
                    break;
                }
            },
            Part::Composed { define, .. } => match define.plan() {
                Some(own) => {
                    files.extend(own);
                    None
                }
                None => {
                    ended = Some(position);
                    break;
                }
            },
        };
        planned.push(Planned {
            part: position,
            files: start..files.len(),
            admitted,
        });
    }
    let staged = match unplanned {
        // A run whose report cannot be recorded refuses the save unstaged.
        Some(_) => None,
        None => Some(publication::stage_with(&files, |_, _| {
            if token.is_cancelled() {
                Err(yamaa_adapters::publisher::Interruption::Cancelled)
            } else {
                Ok(())
            }
        })),
    };
    let paths = files
        .iter()
        .map(|file| file.path().to_owned())
        .collect::<Vec<_>>();
    drop(files);
    if let Some((position, issues)) = unplanned {
        if let Part::Built { build, .. } = &mut parts[position] {
            build.refuse(issues);
            build.measure_save("refused");
        }
        return Err(parts[position].refusal(subject, Vec::new()));
    }
    let staged = staged.expect("a planned save stages");
    // A save cancelled while it staged has removed what it staged.
    if matches!(&staged, Err(stop) if matches!(stop.cause, Cause::Cancelled)) {
        return Err(Failure::cancelled(action));
    }
    // D74: poll once more, after every file is staged and before the first
    // commit; a cancelled save aborts what it staged and writes nothing.
    if staged.is_ok() && token.is_cancelled() {
        if let Ok(staged) = staged {
            staged.abort();
        }
        return Err(Failure::cancelled(action));
    }
    let committed = staged.and_then(publication::Staged::commit);
    let (written, mut stop) = match committed {
        Ok(written) => (written, None),
        Err(stop) => (paths[..stop.committed].to_vec(), Some(stop)),
    };
    let mut stopped = None;
    for Planned {
        part,
        files,
        admitted,
    } in planned
    {
        let committed = written.len().clamp(files.start, files.end) - files.start;
        let own = stop.take_if(|stop| files.contains(&stop.file));
        if own.is_some() {
            stopped = Some(part);
        }
        // A collision names the earlier file within its own part, or `None`
        // when another part writes it.
        let local = own.map(|stop| {
            let cause = match stop.cause {
                Cause::Collision { earlier } if files.contains(&earlier) => Cause::Collision {
                    earlier: earlier - files.start,
                },
                Cause::Collision { .. } => return (stop.file - files.start, None),
                cause => cause,
            };
            (stop.file - files.start, Some(cause))
        });
        match &mut parts[part] {
            Part::Built { build, .. } => {
                let admitted = admitted.expect("a run's plan admits its observations");
                let local = local.map(|(file, cause)| {
                    (
                        file,
                        cause.unwrap_or(Cause::Collision {
                            earlier: usize::MAX,
                        }),
                    )
                });
                build.measure_save(if local.is_some() || written.len() < files.end {
                    "refused"
                } else if !build.accepted() {
                    "failed"
                } else {
                    "succeeded"
                });
                build.record(admitted, committed, local);
            }
            Part::Composed { define, .. } => match local {
                Some((_, None)) => define.refuse(publication::shared_target()),
                Some((file, Some(cause))) => define.record(committed, Some((file, cause))),
                None => define.record(committed, None),
            },
        }
    }
    if let Some(part) = stopped.or(ended) {
        return Err(parts[part].refusal(subject, written));
    }
    if failed {
        let report = Report {
            diagnostics: parts
                .iter()
                .flat_map(|part| part.report().diagnostics)
                .collect(),
        };
        return Err(Failure::rejected(action, &report).with_paths(written));
    }
    Ok(written)
}
