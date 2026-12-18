//! One save: every file a save writes, across every member of an outcome,
//! opened for writing, staged beside its target, then committed in order.
//! Between staging and the first commit nothing is visible at any target, so a
//! save stopped there writes nothing (D74).
//!
//! Each file goes through the engine's one publisher port, the adapters'
//! `publisher` (#3030 section 2.10). The files come encoded: a save never
//! encodes again.
use crate::file_publication as file;
use std::{
    any::Any,
    panic::{catch_unwind, AssertUnwindSafe},
};
use yamaa_adapters::publisher::{
    keeping, AnchoredTarget, Interruption, Leftover, Publisher, Staging,
};

/// `partitions` holds where each partition of the bytes ends, the last at their
/// length, for a file published a partition at a time (D264); none for a file
/// published whole.
pub struct File<'a> {
    pub(crate) target: &'a AnchoredTarget,
    pub(crate) written: &'a str,
    pub(crate) bytes: &'a [u8],
    pub(crate) partitions: &'a [usize],
}
impl File<'_> {
    pub fn path(&self) -> &str {
        self.target.path()
    }
}

/// Where a save stopped: the position of the file in save order, how many
/// files before it replaced their targets, and why.
#[derive(Debug)]
pub struct Stop {
    pub file: usize,
    pub committed: usize,
    pub cause: Cause,
}
pub enum Cause {
    Target(file::Error),
    Collision {
        earlier: usize,
    },
    Stage(file::Error),
    /// The save was cancelled between two partitions of the file (D264).
    Cancelled,
    Commit(file::Error),
    Unwind(Box<dyn Any + Send>),
}
impl std::fmt::Debug for Cause {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Target(error) => formatter.debug_tuple("Target").field(error).finish(),
            Self::Collision { earlier } => formatter
                .debug_struct("Collision")
                .field("earlier", earlier)
                .finish(),
            Self::Stage(error) => formatter.debug_tuple("Stage").field(error).finish(),
            Self::Cancelled => formatter.write_str("Cancelled"),
            Self::Commit(error) => formatter.debug_tuple("Commit").field(error).finish(),
            Self::Unwind(_) => formatter.write_str("Unwind"),
        }
    }
}

/// Dropping it before it is committed removes it.
struct StagedFile {
    publisher: Publisher,
    staging: Option<Staging>,
    path: String,
}
impl Drop for StagedFile {
    fn drop(&mut self) {
        if let Some(staging) = self.staging.take() {
            let _ = catch_unwind(AssertUnwindSafe(|| self.publisher.abort(staging)));
        }
    }
}
/// Dropping it removes every staged file; the save's directory locks are
/// released after the last file is committed or removed.
pub struct Staged {
    files: Vec<StagedFile>,
    locks: file::Locks,
}

/// Open every file's target, then stage every file, in save order. A target
/// that cannot be written, two files that name one target, or a file that
/// cannot be staged stop the save before any target is replaced, and every
/// file already staged is removed.
pub fn stage(files: &[File<'_>]) -> Result<Staged, Stop> {
    stage_with(files, |_, _| Ok(()))
}

/// [`stage`], calling `between` before each partition of a file after its
/// first, with the file's position in save order and the partition's
/// (D264). A cancellation or a failure stops the save there, before any
/// target is replaced: the file's partial staged file and every file
/// already staged are removed.
pub fn stage_with(
    files: &[File<'_>],
    mut between: impl FnMut(usize, usize) -> Result<(), Interruption>,
) -> Result<Staged, Stop> {
    let mut publishers: Vec<Publisher> = Vec::with_capacity(files.len());
    for (index, file) in files.iter().enumerate() {
        let stop = |cause| Stop {
            file: index,
            committed: 0,
            cause,
        };
        let publisher = file
            .target
            .publisher(file.written)
            .map_err(|error| stop(Cause::Target(error)))?;
        for (earlier, prior) in publishers.iter().enumerate() {
            match publisher.same_target(prior) {
                Ok(false) => {}
                Ok(true) => return Err(stop(Cause::Collision { earlier })),
                Err(error) => return Err(stop(Cause::Target(error))),
            }
        }
        publishers.push(publisher);
    }
    let mut staged = Staged {
        files: Vec::with_capacity(files.len()),
        locks: file::Locks::default(),
    };
    for (index, (publisher, file)) in publishers.into_iter().zip(files).enumerate() {
        let locks = &mut staged.locks;
        let between = &mut between;
        let cause = match catch_unwind(AssertUnwindSafe(|| {
            publisher.stage(
                locks,
                file.written,
                file.bytes,
                file.partitions,
                &mut |partition| between(index, partition),
            )
        })) {
            Ok(Ok(staging)) => {
                staged.files.push(StagedFile {
                    publisher,
                    staging: Some(staging),
                    path: file.path().to_owned(),
                });
                continue;
            }
            Ok(Err(Interruption::Failed(error))) => Cause::Stage(error),
            Ok(Err(Interruption::Cancelled)) => Cause::Cancelled,
            Err(payload) => Cause::Unwind(payload),
        };
        return Err(staged.stop(index, 0, cause));
    }
    Ok(staged)
}

impl Staged {
    /// Replace each target in save order and return every file's path. The
    /// first file that cannot replace its target stops the save: the files
    /// before it stay replaced, and it and every later file are removed.
    pub fn commit(self) -> Result<Vec<String>, Stop> {
        self.commit_with(|_| Ok(()))
    }
    /// [`Self::commit`], first calling `before` with each file's position;
    /// an error it returns fails that file's commit.
    pub fn commit_with(
        mut self,
        mut before: impl FnMut(usize) -> Result<(), file::Error>,
    ) -> Result<Vec<String>, Stop> {
        let mut pending = std::mem::take(&mut self.files);
        pending.reverse();
        let mut paths = Vec::with_capacity(pending.len());
        while let Some(mut file) = pending.pop() {
            let index = paths.len();
            let staging = file.staging.take().expect("a staged file");
            let publisher = &file.publisher;
            let cause = match catch_unwind(AssertUnwindSafe(|| before(index))) {
                Ok(Ok(())) => match catch_unwind(AssertUnwindSafe(|| publisher.commit(staging))) {
                    Ok(Ok(())) => {
                        paths.push(std::mem::take(&mut file.path));
                        continue;
                    }
                    Ok(Err(error)) => Cause::Commit(error),
                    Err(payload) => Cause::Unwind(payload),
                },
                Ok(Err(error)) => Cause::Commit(match publisher.abort(staging) {
                    Ok(()) => error,
                    Err(leftover) => keeping(error, leftover),
                }),
                Err(payload) => {
                    let _ = publisher.abort(staging);
                    Cause::Unwind(payload)
                }
            };
            pending.reverse();
            self.files = pending;
            return Err(self.stop(index, index, cause));
        }
        Ok(paths)
    }
    pub fn abort(mut self) {
        self.remove();
    }
    /// Returns the first removal that left something behind.
    fn remove(&mut self) -> Option<Leftover> {
        let mut first = None;
        for mut file in std::mem::take(&mut self.files) {
            let Some(staging) = file.staging.take() else {
                continue;
            };
            let removed = catch_unwind(AssertUnwindSafe(|| file.publisher.abort(staging)));
            if let Ok(Err(leftover)) = removed {
                first.get_or_insert(leftover);
            }
        }
        first
    }
    fn stop(mut self, file: usize, committed: usize, cause: Cause) -> Stop {
        let cause = match (self.remove(), cause) {
            (Some(leftover), Cause::Stage(error)) => Cause::Stage(keeping(error, leftover)),
            (Some(leftover), Cause::Commit(error)) => Cause::Commit(keeping(error, leftover)),
            (_, cause) => cause,
        };
        Stop {
            file,
            committed,
            cause,
        }
    }
}
impl Drop for Staged {
    fn drop(&mut self) {
        self.remove();
        // The locks are released after every staged file is gone.
        drop(std::mem::take(&mut self.locks));
    }
}

/// The finding of a file whose target an earlier file of another member of
/// the same save also writes.
pub fn shared_target() -> Vec<yamaa_core::diagnostic::Diagnostic> {
    crate::file_application::publication_failure(&file::Error::InvalidTarget)
}
