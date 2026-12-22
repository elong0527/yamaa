//! The supported Rust API: a small facade over `yamaa-application`,
//! `yamaa-adapters` and `yamaa-core`.
//!
//! An embedder configures one [`Engine`] and calls its use cases: check, run
//! and save, submission and resolve through the request [`Engine::spec`] or
//! [`Engine::project`] gives, and `read_odm` and `file_type`, beside the free
//! [`lint()`], [`schema()`], [`conditions()`], [`info()`] and [`selftest()`]. All
//! physical access goes through a resolver; local files are just the default
//! resolver. The use cases carry runnable examples, and `examples/memory.rs`
//! runs one specification entirely from memory.
//!
//! The command line's commands are a facade use case too: [`cli`] holds what
//! the `yamaa` binary and the host packages' command-line entries run, over
//! an engine their [`cli::Runtime`] configures.
//!
//! An embedder looks at the crate root, which re-exports what configures an
//! engine or comes back from one. A binding author, who implements a port,
//! looks in [`host`] and [`scalar`]. The hidden `host_internal` module is not
//! part of the public API and any release may change it, as may the
//! application layer, the adapters and core.
//!
//! The facade forwards the `yaml`, `parquet`, `readstat` and `odm` format
//! features to `yamaa-adapters`, all on by default, and builds with any
//! combination of them. With no format feature, the CSV route remains. The
//! `arrow` feature, also on by default, is not a format: it gives a table its
//! Arrow form, admits host frames and reads an output as a stream. A build
//! without it links no Arrow crate unless `parquet` brings Arrow for its own
//! reader. A capability a build omits surfaces its stable code
//! (`yaml_reader_unavailable`, `parquet_reader_unavailable`,
//! `sas_reader_unavailable`, `odm_reader_unavailable`,
//! `parquet_codec_unavailable`) as diagnostics or as a
//! [`FailureKind::Unavailable`] failure, and [`Engine::read_odm`] without
//! `odm` fails with `FailureKind::Unavailable { feature: "odm" }`.
//!
//! Malformed Parquet input can make the Parquet or Arrow crate panic. The
//! engine contains each such panic as a finding and keeps it off stderr: its
//! first native decode wraps the process's panic hook, once, and passes every
//! other panic to the hook it wraps. An embedder with its own hook should set
//! it before the engine's first Parquet read: stable Rust has no atomic hook
//! update, so a hook that another thread sets during the wrap is replaced. A
//! hook set later replaces the wrapper and runs for every panic, contained
//! ones included.
#![deny(unsafe_code)]

pub mod api;
pub mod cancel;
pub mod cli;
pub mod conditions;
pub mod diagnostic;
pub mod engine;
pub mod error;
pub mod file_type;
pub mod host;
#[doc(hidden)]
pub mod host_internal;
pub mod info;
pub mod lint;
pub mod odm;
pub mod progress;
pub mod scalar;
pub mod schema;
pub mod selftest;
#[cfg(feature = "arrow")]
pub mod stream;
pub mod table;
pub mod text;
pub mod unverified;

mod internal;
mod members;
mod outcome;
mod plan;

pub use api::{
    Check, Plans, ProjectRequest, ProjectRun, Run, SpecRequest, Status, Submission,
    SubmissionOptions, SECTIONS, STATUSES,
};
pub use cancel::CancellationToken;
pub use conditions::{conditions, Condition, ConditionCode, Conditions, CONDITION_COLUMNS};
pub use diagnostic::{
    ContextValue, Diagnostic, DiagnosticContext, Location, Phase, Position, Severity, SourceSpan,
    ISSUE_COLUMNS, PHASES, REPORT_COLUMNS, REPORT_KINDS, REPORT_OUTCOMES, SEVERITIES,
};
pub use engine::{Engine, EngineOptions, Partitions};
pub use error::{Failure, FailureKind, TableError};
pub use file_type::{FileType, FILE_TYPES};
pub use host::functions::{HostLanguage, ProjectFunctions};
pub use host::resolver::{MemoryResolver, ResourceResolver};
pub use info::{info, Host, Info, FEATURES, HOSTS};
pub use lint::{lint, Lint, LintFinding, LINT_COLUMNS, LINT_FINDINGS};
pub use odm::{OdmOptions, ODM_COLUMNS};
pub use progress::{
    Division, ProgressCallback, ProgressEvent, ProgressKind, ProgressPhase, Timing, Timings,
    PROGRESS_KINDS, PROGRESS_PHASES, TIMING_COLUMNS,
};
pub use schema::schema;
pub use selftest::{selftest, SelfTest, SelfTestCase, SELFTEST_COLUMNS};
#[cfg(feature = "arrow")]
pub use stream::{Batches, RunGuard, StreamProgress, Streamed};
#[cfg(feature = "arrow")]
pub use table::{
    Array, DataType, Date32Array, FFI_ArrowArrayStream, Field, Fields, Float64Array, Int64Array,
    LargeStringArray, ListArray, RecordBatch, SchemaRef, StringArray, StringViewArray,
    Time32SecondArray, TimeUnit, TimestampSecondArray,
};
pub use table::{InputFrame, Table};
pub use text::Summary;
pub use unverified::{UnverifiedField, UNVERIFIED_COLUMNS};

/// Version of the shared core compiled into a native installation.
pub const VERSION: &str = yamaa_core::VERSION;

#[cfg(all(test, unix))]
#[allow(dead_code)]
#[path = "../tests/support/scratch.rs"]
mod test_scratch;

#[cfg(test)]
mod tests {
    #[test]
    fn version_matches_the_shared_core() {
        assert_eq!(crate::VERSION, yamaa_core::VERSION);
    }
}
